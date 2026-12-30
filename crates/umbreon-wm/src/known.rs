//! What Linux programs say of themselves in their .desktop file and Windows ones do not: category and a few words.
//! 0 Internet, 1 Multimedia, 2 Development, 3 Games, 4 Graphics, 5 Office, 6 Education, 7 System, 8 Utilities.

/// Part of the program's file name, or of its shown name, in lower case.
const KNOWN: &[(&str, u8, &str)] = &[
    ("firefox", 0, "Web Browser"),
    ("msedge", 0, "Web Browser"),
    ("chrome", 0, "Web Browser"),
    ("zen browser", 0, "Web Browser"),
    ("brave", 0, "Web Browser"),
    ("opera", 0, "Web Browser"),
    ("vivaldi", 0, "Web Browser"),
    ("discord", 0, "Internet Messenger"),
    ("telegram", 0, "Internet Messenger"),
    ("whatsapp", 0, "Internet Messenger"),
    ("signal", 0, "Internet Messenger"),
    ("slack", 0, "Internet Messenger"),
    ("teams", 0, "Meetings and Chat"),
    ("zoom", 0, "Meetings"),
    ("thunderbird", 0, "Mail Client"),
    ("outlook", 0, "Mail Client"),
    ("qbittorrent", 0, "BitTorrent Client"),
    ("filezilla", 0, "FTP Client"),
    ("kde connect", 0, "Device Synchronization"),
    ("phone link", 0, "Device Synchronization"),
    ("sunshine", 0, "Self-hosted game stream host for Moonlight"),
    ("moonlight", 0, "Game Streaming"),
    ("mstsc", 0, "Remote Desktop"),
    ("quick assist", 0, "Remote Help"),
    ("spotify", 1, "Music Player"),
    ("supersonic", 1, "Music Client"),
    ("jellyfin", 1, "Media Client"),
    ("plex", 1, "Media Client"),
    ("vlc", 1, "Media Player"),
    ("mpv", 1, "Media Player"),
    ("media player", 1, "Media Player"),
    ("wmplayer", 1, "Media Player"),
    ("obs studio", 1, "Streaming and Recording"),
    ("obs64", 1, "Streaming and Recording"),
    ("audacity", 1, "Sound Editor"),
    ("clipchamp", 1, "Video Editor"),
    ("davinci", 1, "Video Editor"),
    ("premiere", 1, "Video Editor"),
    ("sound recorder", 1, "Sound Recorder"),
    ("camera", 1, "Camera"),
    ("easyeffects", 1, "Audio Effects"),
    ("voicemeeter", 1, "Audio Mixer"),
    ("visual studio", 2, "Code Editor"),
    ("zed", 2, "Code Editor"),
    ("sublime", 2, "Code Editor"),
    ("notepad++", 2, "Code Editor"),
    ("jetbrains", 2, "Development Environment"),
    ("intellij", 2, "Development Environment"),
    ("rider", 2, "Development Environment"),
    ("pycharm", 2, "Development Environment"),
    ("webstorm", 2, "Development Environment"),
    ("android studio", 2, "Development Environment"),
    ("unity", 2, "Game Engine"),
    ("unreal", 2, "Game Engine"),
    ("godot", 2, "Game Engine"),
    ("docker", 2, "Containers"),
    ("git bash", 2, "Terminal"),
    ("git gui", 2, "Git Client"),
    ("github desktop", 2, "Git Client"),
    ("gitkraken", 2, "Git Client"),
    ("postman", 2, "API Client"),
    ("powershell_ise", 2, "Script Editor"),
    ("dev home", 2, "Development Tools"),
    ("steam", 3, "Application for managing and playing games on Steam"),
    ("ankama", 3, "The Ankama Launcher"),
    ("epic games", 3, "Game Launcher"),
    ("battle.net", 3, "Game Launcher"),
    ("gog galaxy", 3, "Game Launcher"),
    ("riot client", 3, "Game Launcher"),
    ("ubisoft", 3, "Game Launcher"),
    ("minecraft", 3, "Game"),
    ("prism launcher", 3, "Minecraft Launcher"),
    ("xbox", 3, "Game Launcher"),
    ("game bar", 3, "Game Overlay"),
    ("solitaire", 3, "Card Games"),
    ("wakfu", 3, "Game"),
    ("dofus", 3, "Game"),
    ("gimp", 4, "Image Editor"),
    ("photoshop", 4, "Image Editor"),
    ("krita", 4, "Digital Painting"),
    ("inkscape", 4, "Vector Graphics Editor"),
    ("illustrator", 4, "Vector Graphics Editor"),
    ("blender", 4, "3D Modeler"),
    ("figma", 4, "Interface Designer"),
    ("paint.net", 4, "Image Editor"),
    ("mspaint", 4, "Drawing Program"),
    ("paint", 4, "Drawing Program"),
    ("photos", 4, "Image Viewer"),
    ("snipping", 4, "Screenshots"),
    ("sharex", 4, "Screenshots"),
    ("winword", 5, "Word Processor"),
    ("excel", 5, "Spreadsheet"),
    ("powerpnt", 5, "Presentation"),
    ("onenote", 5, "Notes"),
    ("libreoffice", 5, "Office"),
    ("onlyoffice", 5, "Office"),
    ("acrobat", 5, "PDF Viewer"),
    ("sumatra", 5, "PDF Viewer"),
    ("obsidian", 5, "Notes"),
    ("notion", 5, "Notes"),
    ("sticky notes", 5, "Notes"),
    ("to do", 5, "Tasks"),
    ("anki", 6, "Flashcards"),
    ("explorer", 7, "File Manager"),
    ("wt", 7, "Terminal"),
    ("windowsterminal", 7, "Terminal"),
    ("terminal", 7, "Terminal"),
    ("powershell", 7, "Terminal"),
    ("cmd", 7, "Terminal"),
    ("taskmgr", 7, "System Monitor"),
    ("perfmon", 7, "System Monitor"),
    ("control", 7, "System Settings"),
    ("immersivecontrolpanel", 7, "System Settings"),
    ("regedit", 7, "Registry"),
    ("windows security", 7, "Antivirus"),
    ("sechealthui", 7, "Antivirus"),
    ("store", 7, "Software"),
    ("onedrive", 8, "File Synchronization"),
    ("bitwarden", 8, "Password Manager"),
    ("keepass", 8, "Password Manager"),
    ("1password", 8, "Password Manager"),
    ("7z", 8, "Archiver"),
    ("winrar", 8, "Archiver"),
    ("notepad", 8, "Text Editor"),
    ("calculator", 8, "Calculator"),
    ("charmap", 8, "Characters"),
    ("magnify", 8, "Screen Magnifier"),
    ("weather", 8, "Weather"),
    ("windowsalarms", 8, "Clock"),
    ("copilot", 8, "Assistant"),
    ("claude", 8, "Assistant"),
    ("virtualbox", 7, "Virtual Machines"),
    ("vmware", 7, "Virtual Machines"),
    ("wireguard", 0, "VPN"),
    ("proton", 0, "VPN"),
    ("mullvad", 0, "VPN"),
];

/// Whole words only: "wt" is not in "Growtopia".
fn holds(s: &str, w: &str) -> bool {
    s.match_indices(w).any(|(i, _)| {
        let side = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        side(s[..i].chars().next_back()) && (w.len() > 3 || side(s[i + w.len()..].chars().next()))
    })
}

/// Category (255: none) and words for a program. `path` in lower case, empty for those of the Store.
pub fn about(id: &str, name: &str, exe: &str, path: &str) -> (u8, &'static str) {
    let id = id.to_ascii_lowercase();
    let find = |s: &str| KNOWN.iter().find(|k| holds(s, k.0)).map(|k| (k.1, k.2));
    if let Some(k) = find(name).or_else(|| find(exe)) {
        return k;
    }
    let game = ["\\steamapps\\", "\\epic games\\", "\\riot games\\", "\\xboxgames\\", "\\games\\", "\\jeux\\", "\\gog galaxy\\games\\", "\\ankama\\"];
    if id.starts_with("steam:") || id.starts_with("com.epicgames") || game.iter().any(|g| path.contains(g)) {
        return (3, "Game");
    }
    if let Some(k) = find(&id) {
        return k;
    }
    if path.contains("\\windows\\system32\\") || path.contains("\\windows\\syswow64\\") || path.starts_with("::") || path.ends_with(".msc") {
        return (7, "System Tool");
    }
    (255, "")
}
