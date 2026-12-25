#!/bin/sh
# In place of scripts/build-release.sh.
mkdir -p target/dist && cd target/dist
printf '#!/bin/sh\necho envai %s\n' "${BUILDS:-1.2.3}" >envai-macos
chmod +x envai-macos
shasum -a 256 envai-macos >envai-macos.sha256
echo build >>"$WORLD/cargo"
