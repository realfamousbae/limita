#!/usr/bin/env bash
set -euo pipefail

archive="dist/lcommit-recap-$VERSION-linux-x64.tar.gz"
package="dist/lcommit-recap-$VERSION-linux-amd64.deb"

mkdir -p dist
bash packaging/portable.sh create "$archive" stage/portable
bash packaging/portable.sh check "$archive"

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

root="$scratch/debian/lcommit-recap"
docs="$root/usr/share/doc/lcommit-recap"
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$docs"
install -m 755 stage/deb/lcommit-recap "$root/usr/bin/"
install -m 644 LICENSE "$docs/copyright"
install -m 644 README.md README.en.md THIRD_PARTY_NOTICES.md "$docs/"

# Compute the actual libc and D-Bus ABI requirements of this runner's binary.
cp packaging/linux/control "$scratch/debian/control"
dependencies=$(cd "$scratch" && dpkg-shlibdeps -O debian/lcommit-recap/usr/bin/lcommit-recap)
[[ $dependencies == shlibs:Depends=?* ]]

cat > "$root/DEBIAN/control" <<CONTROL
Package: lcommit-recap
Version: $VERSION
Architecture: amd64
Maintainer: realfamousbae <realfamousbae@users.noreply.github.com>
Section: vcs
Priority: optional
Homepage: https://github.com/realfamousbae/lcommit-recap
Depends: git (>= 2.36), ${dependencies#shlibs:Depends=}
Recommends: gnome-keyring
Description: Personal Git activity and diff viewer for the terminal
 Summarizes local repositories, compares periods and displays patches.
CONTROL

dpkg-deb --build --root-owner-group "$root" "$package"
dpkg-deb --info "$package"

verify_installed_version() {
    local expected_version=$1
    local staged_binary=$2

    dpkg-query -W -f="\${Version}\n" lcommit-recap | grep -Fx "$expected_version"
    cmp "$staged_binary" /usr/bin/lcommit-recap
}

# Install a synthetic predecessor from its own directory, outside dist/.
previous="$scratch/previous"
cp -R "$root" "$previous"
sed -i 's/^Version: .*/Version: 0.0.1/' "$previous/DEBIAN/control"
install -m 755 stage/portable/lcommit-recap "$previous/usr/bin/"
dpkg-deb --build --root-owner-group "$previous" "$scratch/previous.deb"

sudo dpkg --install "$scratch/previous.deb"
verify_installed_version '0.0.1' stage/portable/lcommit-recap

sudo dpkg --install "$package"
verify_installed_version "$VERSION" stage/deb/lcommit-recap

/usr/bin/lcommit-recap --version | grep -Fx "lcommit-recap $VERSION"
/usr/bin/lcommit-recap --help

sudo dpkg --remove lcommit-recap
test ! -e /usr/bin/lcommit-recap
