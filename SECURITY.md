# Security

Please report security problems [privately](https://github.com/AtaraxyState/umbreon/security/advisories/new), not in a public issue.
Only the latest version is maintained.

What Umbreon does that is worth knowing when you look for one:

- It can run with administrator rights, started by a scheduled task. Its copy in Program Files can only be changed by an administrator;
  programs it starts from shortcuts do not get these rights. Its settings are in `%APPDATA%\umbreon`, which any program of the user can
  write to.
- It has a global keyboard and mouse hook, for its shortcuts. Keys are not recorded.
- It goes online for the weather (Open-Meteo, when a place is set), exchange rates (European Central Bank) and palettes made by others
  (`api.noctalia.dev`), always over HTTPS.
- The program is not signed. Releases are built by GitHub, with checksums and a provenance that `gh attestation verify` can check.
