# The library of Ghostty comes ready made only for the Mac, so on Linux it is built from its source, into deps/ghostty-vt.
# For any x86 processor: without that, zig builds for the machine it runs on, and ph dies with "invalid opcode" on another.
set -eu
version=$(sed -n 's/^GHOSTTY_VT_VERSION *:= *//p' Makefile); to=$PWD/deps/ghostty-vt; work=$(mktemp -d); cd "$work"
curl -fsSLo source.tgz "https://release.files.ghostty.org/libghostty-vt/$version/libghostty-vt-$version.tar.gz"
mkdir src zig; tar xzf source.tgz -C src --strip-components 1
zig=$(sed -n 's/.*minimum_zig_version *= *"\([^"]*\)".*/\1/p' src/build.zig.zon)
curl -fsSLo zig.txz "https://ziglang.org/download/$zig/zig-x86_64-linux-$zig.tar.xz"; tar xJf zig.txz -C zig --strip-components 1
sha256sum source.tgz zig.txz
cd src; ../zig/zig build -Demit-lib-vt=true -Doptimize=ReleaseFast -Dtarget=x86_64-linux-gnu -Dcpu=baseline
mkdir -p "$to"; cp -R zig-out/lib "$to/"; echo "$version" > "$to/VERSION"; ls -l "$to/lib"
