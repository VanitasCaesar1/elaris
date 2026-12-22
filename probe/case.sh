#!/bin/sh
# Inside a clean distribution: install the repackaged release, then play the clips.
set -eu
base=$1; before=$2; cd /probe
case $base in
ubuntu*|debian*)
    export DEBIAN_FRONTEND=noninteractive; apt-get update -qq
    have() { dpkg -l | awk '/libavcodec/{print $2,$3}' | tr '\n' ' '; }
    case $before in
    none) ;;
    old) apt-get install -y -qq ./old.deb >/dev/null 2>&1; echo "RESULT $CASE with 0.1.0: [$(have)]" ;;
    *) apt-get install -y -qq --no-install-recommends $before >/dev/null 2>&1; echo "RESULT $CASE before: [$(have)]" ;;
    esac
    apt-get install -y ./new.deb >/tmp/i 2>&1 || { tail -30 /tmp/i; exit 1; }
    grep -E 'newly installed|Need to get|disk space|REMOVED' /tmp/i | sed "s/^/RESULT   /"
    echo "RESULT $CASE after: [$(have)]"; dpkg -s elaris | grep -E '^(Version|Recommends)'
    apt-get install -y -qq --no-install-recommends xvfb xauth mesa-vulkan-drivers python3 procps >/dev/null 2>&1 ;;
fedora*)
    have() { rpm -qa | grep -iE 'avcodec|ffmpeg-libs|openh264' | sort | tr '\n' ' '; }
    case $before in
    none) ;;
    old) dnf -y -q install ./old.rpm >/dev/null 2>&1; echo "RESULT $CASE with 0.1.0: [$(have)]" ;;
    rpmfusion) dnf -y -q install "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" >/dev/null 2>&1
        dnf -y -q install ffmpeg-libs >/dev/null 2>&1; echo "RESULT $CASE before: [$(have)]" ;;
    esac
    dnf -y install ./new.rpm >/tmp/i 2>&1 || { tail -30 /tmp/i; exit 1; }
    grep -E 'Total size|After this|Installing: |Removing' /tmp/i | sed "s/^/RESULT   /"
    echo "RESULT $CASE after: [$(have)]"; rpm -q --recommends elaris
    dnf -y -q install xorg-x11-server-Xvfb xauth mesa-vulkan-drivers python3 procps-ng >/dev/null 2>&1 ;;
esac
useradd -m probe 2>/dev/null || true
setpriv --reuid probe --regid probe --clear-groups --inh-caps=-all xvfb-run -a -s "-screen 0 1280x900x24" python3 probe.py elaris
