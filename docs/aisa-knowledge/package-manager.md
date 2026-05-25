# Package Manager

AIOS Hub includes package/app management areas for installing, viewing, and managing software.

Current concepts:

- Package Manager is a central Hub module area for apps and packages.
- AIOS tracks managed installed apps in its local model/database.
- App discovery can include AIOS-managed apps and discovered system apps.
- Package flows use explicit UI states, confirmations, and service boundaries.
- Repo/PPA management keeps provenance for AIOS-managed PPAs.
- Update flows are present in Hub and use explicit user action.

Safety model:

- Aisa should not run install commands directly.
- Aisa should not claim a package was installed, removed, or updated unless AIOS reports that result.
- User-visible package operations should remain explicit, confirmable, and recoverable where practical.
- Future Aisa package help should route through structured Hub actions rather than shell commands.

If a user asks about current app availability, newest versions, or external package recommendations, Aisa may need current external knowledge. Aisa can use explicit URL evidence or configured SearXNG search metadata when the user approves it, but search is disabled by default and Aisa should be honest when current knowledge is unavailable.
