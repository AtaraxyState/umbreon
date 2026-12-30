"=== Explorer in full screen by itself (F11)"
[void](Send-Umbreon 'workspace-switch 2'); Start-Sleep 1; Start-Process explorer; Start-Sleep 4; "front $(Front) | $(Bars)"
Key 0x7A 2000; "F11: front $(Front) | $(Bars)"; Photo f0 3840 2160 0 0
[void](Send-Umbreon 'workspace-switch 1'); Start-Sleep 1; "workspace 1: front $(Front) | $(Bars)"
[void](Send-Umbreon 'workspace-switch 2'); Start-Sleep 1; "workspace 2: front $(Front) | $(Bars)"
Key 0x7A 2000; "F11 again: front $(Front) | $(Bars)"; Photo f1 3840 2160 0 0
[void](Send-Umbreon 'window-close'); Start-Sleep 2; [void](Send-Umbreon 'workspace-switch 1'); Start-Sleep 1; "closed: front $(Front) | $(Bars)"
"=== our own full screen"; [void](Send-Umbreon 'window-toggle-fullscreen'); Start-Sleep 1; "on: front $(Front) | $(Bars)"
[void](Send-Umbreon 'window-toggle-fullscreen'); Start-Sleep 1; "off: front $(Front) | $(Bars)"
