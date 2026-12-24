# Security policy

## Supported versions
Only the latest release receives fixes.

## Reporting a vulnerability
Please **do not open a public issue**. Use **Security → Report a vulnerability** (GitHub private vulnerability reporting) on this repository. If that button is not available, open an issue that only asks for a private contact, with no details.

Include the Metra version, Android version, steps to reproduce and, if possible, a small file that triggers it. Remove personal data from the file first. This is a personal project, so replies are best-effort.

## Privacy and network activity
All file reading, editing and hashing happens **on the device, offline**. Files and metadata are never uploaded. There are no accounts, ads or analytics.

Metra itself uses the network only for:

| When | Host | What the server can see |
| --- | --- | --- |
| You tap **Check for updates** | `api.github.com` (GitHub Releases) | your IP address |
| A map is on screen (Details preview or Pin on map), **Map** layer | `basemaps.cartocdn.com` (CARTO) | your IP address and the area shown, which for the Details preview is where the file was taken |
| Same, **Satellite** layer | `server.arcgisonline.com` (Esri) and `basemaps.cartocdn.com` (labels) | the same |

Note that the Details preview loads by itself for a file that has a location, when you are online. Typing coordinates manually needs no network.

**Open in Maps** and the release page link hand over to another app (Google Maps or your browser) only when you tap them; the coordinates are then sent by that app.
