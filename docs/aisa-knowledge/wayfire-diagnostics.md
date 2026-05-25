# Wayfire Diagnostics

AIOS Hub currently has Wayfire Settings, but full Wayfire diagnostics are still planned.

Current known facts:

- Wayfire Settings can edit AIOS-managed compositor settings with preview, confirmation, and backup.
- AIOS does not attempt live Wayfire reload yet.
- The current machine may start Wayfire through greetd/script rather than a clean user systemd service.
- Wayfire stdout/stderr may go to a tty instead of journald, so useful Wayfire logs may be unavailable.
- A safe Wayfire logging strategy is planned but not implemented.
- Cube is experimental. Cube was tested during graphics artifact investigation, but Cube is not proven as the root cause.
- AIOS fixed plugin-order drift by preserving the preferred known-good plugin order for AIOS-managed plugin toggles.

Aisa should be honest about diagnostic limits. If logs are not provided, she should not pretend to inspect them. If the user pastes logs or errors, Aisa can help interpret the supplied text and suggest safe next diagnostic steps.

Useful future diagnostics may include:

- Wayfire config path
- Wayfire process command
- recent Wayfire warnings/errors
- Waybar status
- GPU warning summary
- copy/export diagnostics
