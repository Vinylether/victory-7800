# Desktop frame observer

Build in an x64 Visual Studio Native Tools shell:

```cmd
cl /std:c++17 /O2 /EHsc main.cpp /link d3d11.lib dxgi.lib user32.lib
main.exe 180 > desktop.csv 2> desktop.log
```

Run in the game's interactive Windows session. The observer uses DXGI desktop duplication at 1920×1080 and records actual desktop updates, their presentation timestamps, accumulated-frame counts, and a fingerprint of the central image. It does not infer generated frames from the title's FPS counter. Save logs outside the repository.

Keep the game in front for the entire measurement, record its native FPS separately, and verify that the vehicle moves continuously through the intended scene. Exclude startup, focus loss and stack profiling. Report the average, minimum one-second and five-second rates, frame intervals and any accumulated updates the observer missed. A changing central fingerprint alone cannot prove driving: traffic, camera motion and weather also change pixels.

These measurements describe the VM desktop. They do not measure network streaming or client decode performance. The observer itself has a small readback cost.

For isolated automated tests, `VICTORY_TEST_PAD_FILE` optionally feeds the first host pad. Each command is nine space-separated values: increasing sequence number, duration in milliseconds (0–30000), decimal button bits, LT, RT, LX, LY, RX, RY. Triggers range 0–1 and sticks −1–1. Start with a neutral command and use atomic replacement with a retry for Windows file sharing. A command cannot renew itself and losing focus cancels it. This is disabled in the normal profile.

The adjacent `pad.ack.json` (for an input named `pad.txt`) records command and focus transitions, including the sequence, active state and number of active input polls. It confirms delivery to the input adapter, not that the game completed an action such as entering a vehicle. Check the driving state separately. JSON readers should retry a partial read; sequence numbers are strings to preserve full integer precision. For controlled measurements, a separate controls file containing `mouse 0` disables mouse camera movement without changing the normal player controls.
