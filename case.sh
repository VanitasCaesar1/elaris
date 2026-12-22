#!/bin/sh
# Runs inside a clean distribution: installs the released package, then plays the clips.
set -eu
base=$1; extra=$2; cd /probe
case $base in
ubuntu*|debian*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    if [ "${base#ubuntu:24}" != "$base" ]; then
        apt-get install -y -qq ./elaris.deb >/tmp/i 2>&1 || { tail -30 /tmp/i; exit 1; }
        dpkg-deb -f elaris.deb Depends Recommends Suggests; app=elaris
    else
        apt-get install -y -qq ./elaris.deb >/tmp/i 2>&1 && app=elaris || { tail -5 /tmp/i; exit 1; }
    fi
    apt-get install -y -qq --no-install-recommends xvfb xauth mesa-vulkan-drivers python3 procps >/dev/null 2>&1
    echo "RESULT $CASE libavcodec from the package alone: $(dpkg -l | awk '/libavcodec/{print $2,$3}' | tr '\n' ' ')"
    [ "$extra" = none ] || { apt-get install -y --no-install-recommends $extra >/tmp/x; grep -iE 'newly installed|Need to get|disk space' /tmp/x; } ;;
fedora*)
    dnf -y -q install ./elaris.rpm >/tmp/i 2>&1 || { tail -30 /tmp/i; exit 1; }
    app=elaris
    dnf -y -q install xorg-x11-server-Xvfb xauth mesa-vulkan-drivers python3 procps-ng >/dev/null 2>&1
    echo "RESULT $CASE libavcodec from the package alone: $(rpm -qa | grep -iE 'avcodec|ffmpeg|openh264' | tr '\n' ' ')"
    case $extra in
    none) ;;
    rpmfusion) dnf -y -q install "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" >/dev/null
        dnf -y install --allowerasing ffmpeg-libs 2>&1 | tail -25 ;;
    *) dnf -y install $extra 2>&1 | grep -vE '^\[|^$' | tail -30 ;;
    esac
    echo "RESULT $CASE after: $(rpm -qa | grep -iE 'avcodec|ffmpeg|openh264' | tr '\n' ' ')"
    rpm -qa --provides | grep -E '^libavcodec.so' | sort -u ;;
arch*)
    pacman -Syu --noconfirm --needed vulkan-swrast vulkan-icd-loader xorg-server-xvfb xorg-xauth python procps-ng ca-certificates fontconfig ttf-dejavu libxcursor libxi libxrandr libxkbcommon-x11 wayland libpulse alsa-lib $([ "$extra" = none ] || echo "$extra") >/tmp/i 2>&1 || { tail -20 /tmp/i; exit 1; }
    mkdir -p /opt; tar -xzf elaris.tar.gz -C /opt; app=/opt/Elaris/bin/elaris; ls /usr/lib/libavcodec* 2>/dev/null || true ;;
esac
ldconfig -p | grep libavcodec || true
useradd -m probe 2>/dev/null || true
CASE="$CASE" setpriv --reuid probe --regid probe --clear-groups --inh-caps=-all xvfb-run -a -s "-screen 0 1280x900x24" python3 probe.py "$app"
if [ "$extra" != none ]; then
    so=$(ldconfig -p | grep -oE 'libavcodec\.so\.[0-9]+' | sort -u | head -1)
    # Naming the library makes the engine say why it can't be used.
    CASE="$CASE (named $so)" LADYBIRD_SYSTEM_FFMPEG_LIBAVCODEC=$so setpriv --reuid probe --regid probe --clear-groups --inh-caps=-all xvfb-run -a -s "-screen 0 1280x900x24" python3 probe.py "$app" | grep -iE 'RESULT|SystemFFmpeg'
fi
