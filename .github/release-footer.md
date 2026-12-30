
---

**Which file?** `umbreon-setup.exe` installs, updates and can be removed from Windows' settings. `umbreon-portable.zip` runs from any folder and installs nothing.

**The program is not signed.** SmartScreen may warn, and Microsoft Defender has removed an installed copy before (`Behavior:Win32/Persistence.A!ml`). Running it without installing has not triggered that so far. Decide for yourself whether to allow it.

**Check a download** against `SHA256SUMS.txt`, or with `gh attestation verify umbreon-setup.exe --repo AtaraxyState/umbreon`, which proves that GitHub built it from this repository.
