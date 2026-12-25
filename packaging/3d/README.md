# Packages of CADCraft 3D

The fork's own packages, under its own name, id and icon: the official ones carry marks a fork may not use (the ArtCraft brand licence, in `docs/brand/` upstream), and the two
applications must live side by side. The files in the folders next to this one stay as upstream wrote them.

| Script | Makes |
|---|---|
| `linux.sh` | AppImage, `.deb` (Debian, Ubuntu, Mint), `.rpm` (Fedora, openSUSE), `.pkg.tar.zst` (Arch and its family), `.tar.gz` |
| `flatpak.sh` | a single-file Flatpak, from that `.tar.gz` |
| `windows.ps1` | an installer for the user's own account (`.msi`, no administrator needed) and a portable `.zip` |
| `macos.sh` | a `.dmg`, signed ad hoc only: the fork has no Apple certificate |

`.github/workflows/release-3d.yml` runs them all. A push to the branch `release-3d` builds the packages and publishes nothing; a tag `3d-v<version>` also
puts them in a **draft** release, which a person publishes.
