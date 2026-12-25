#!/bin/sh
set -eu
test "$ANDROID_HOME" = /tools/android
test "$(ls "$ANDROID_HOME/platforms")" = android-@API@
test "$(cat "$ANDROID_HOME/platforms/android-@API@/android.jar")" = "@API@"
if test -n "@NDK@"; then
    test "$(ls "$ANDROID_HOME/ndk")" = "@NDK@"
    ndk="$ANDROID_HOME/ndk/@NDK@"
    test -r "$ndk/ndk-build"
    if touch "$ndk/unexpected" 2>/dev/null; then exit 31; fi
else
    test ! -e "$ANDROID_HOME/ndk"
fi
case " $* " in
    *" --test-dry-run "*) skip=1; mark='<skipped/>' ;;
    *" --tests probe.JavaTest.sameName "*) skip=0; mark='' ;;
    *) exit 32 ;;
esac
out=alpha/build/test-results/testDebugUnitTest
/shardpacer runner-android-report :alpha:testDebugUnitTest "$PWD/$out"
mkdir -p "$out"
cat > "$out/TEST-probe.xml" <<XML
<testsuite tests="1" failures="0" errors="0" skipped="$skip">
<testcase name="sameName" classname="probe.JavaTest" time="0.001">$mark</testcase>
</testsuite>
XML
