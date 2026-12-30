//! The weather of the place in the settings, from Open-Meteo, as Noctalia does. Asked only when the control centre opens and
//! the last answer is older than half an hour: nothing runs in between.
use crate::web;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use umbreon_ui::control::{Sky, sky_of, weekday};
use umbreon_ui::json::Json;

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// Where a place is: its name as people read it, latitude, longitude.
fn find(address: &str) -> Result<(String, f64, f64), String> {
    // The service finds names, not addresses: the first part is the name, the rest tells apart places with that name.
    let mut parts = address.split(',').map(str::trim).filter(|p| !p.is_empty());
    let name = parts.next().ok_or("No location set")?;
    let rest: Vec<String> = parts.map(|p| p.to_lowercase()).collect();
    let b = web::get("geocoding-api.open-meteo.com", &format!("/v1/search?name={}&count=10&language=en&format=json", web::escaped(name))).ok_or("Open-Meteo does not answer.")?;
    let j = Json::read(core::str::from_utf8(&b).unwrap_or("")).ok_or("Open-Meteo's answer cannot be read.")?;
    let all = j.get("results").map(Json::list).unwrap_or(&[]);
    let fits = |r: &Json| rest.iter().all(|p| ["country", "admin1", "admin2", "country_code"].iter().any(|k| r.string(k).to_lowercase().contains(p.as_str())));
    let r = all.iter().find(|r| fits(r)).or(all.first()).ok_or_else(|| format!("No place called {address} was found."))?;
    let (lat, lon) = (r.get("latitude").and_then(Json::number).ok_or("No latitude.")?, r.get("longitude").and_then(Json::number).ok_or("No longitude.")?);
    let country = r.string("country");
    let place = if country.is_empty() { r.string("name").to_string() } else { format!("{}, {country}", r.string("name")) };
    Ok((place, lat, lon))
}

/// "2026-12-27T08:42" -> "08:42".
fn clock(t: &str) -> String {
    t.split_once('T').map_or(t, |p| p.1).to_string()
}

/// Slow: two questions to the service.
pub fn ask(address: &str, fahrenheit: bool) -> Result<Sky, String> {
    let (place, lat, lon) = find(address)?;
    let units = if fahrenheit { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" };
    let path = format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max&hourly=temperature_2m,weather_code,is_day\
         &timezone=auto&forecast_days=7{units}"
    );
    let b = web::get("api.open-meteo.com", &path).ok_or("Open-Meteo does not answer.")?;
    let j = Json::read(core::str::from_utf8(&b).unwrap_or("")).ok_or("Open-Meteo's answer cannot be read.")?;
    let now = j.get("current").ok_or("No current weather.")?;
    let num = |t: &Json, k: &str| t.get(k).and_then(Json::number).unwrap_or(0.0) as f32;
    let (daily, hourly) = (j.get("daily").ok_or("No forecast.")?, j.get("hourly").ok_or("No forecast.")?);
    let list = |t: &Json, k: &str| t.get(k).map(Json::list).unwrap_or(&[]).to_vec();
    let at = |l: &[Json], i: usize| l.get(i).and_then(Json::number).unwrap_or(0.0) as f32;
    let (code, day) = (num(now, "weather_code") as u32, num(now, "is_day") != 0.0);
    let (icon, said) = sky_of(code, day);
    let (dt, dc, dhi, dlo) = (list(daily, "time"), list(daily, "weather_code"), list(daily, "temperature_2m_max"), list(daily, "temperature_2m_min"));
    let days = dt
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let d = d.text().unwrap_or("");
            let mut n = d.split('-').filter_map(|p| p.parse::<i32>().ok());
            let name = match (i, n.next(), n.next(), n.next()) {
                (0, ..) => "Today".to_string(),
                (_, Some(y), Some(m), Some(dd)) => DAYS[weekday((y, m as u32, dd as u32)) as usize % 7].to_string(),
                _ => d.to_string(),
            };
            (name, sky_of(at(&dc, i) as u32, true).0, at(&dlo, i), at(&dhi, i))
        })
        .collect();
    // From the hour it is there.
    let (ht, hc, hv, hd) = (list(hourly, "time"), list(hourly, "weather_code"), list(hourly, "temperature_2m"), list(hourly, "is_day"));
    let this = now.string("time").get(..13).unwrap_or("").to_string();
    let from = ht.iter().position(|t| t.text().is_some_and(|t| t.starts_with(&this))).unwrap_or(0);
    let hours = (from..ht.len().min(from + 8)).map(|i| (clock(ht[i].text().unwrap_or("")), sky_of(at(&hc, i) as u32, at(&hd, i) != 0.0).0, at(&hv, i))).collect();
    let first = |k: &str| list(daily, k).first().and_then(|v| v.text().map(clock)).unwrap_or_default();
    Ok(Sky {
        place,
        icon,
        said: said.into(),
        now: num(now, "temperature_2m"),
        feels: num(now, "apparent_temperature"),
        low: at(&dlo, 0),
        high: at(&dhi, 0),
        wind: num(now, "wind_speed_10m"),
        units: if fahrenheit { ("°F", "mph") } else { ("°C", "km/h") },
        sunrise: first("sunrise"),
        sunset: first("sunset"),
        elevation: num(&j, "elevation"),
        uv: at(&list(daily, "uv_index_max"), 0),
        zone: j.string("timezone_abbreviation").to_string(),
        days,
        hours,
    })
}
