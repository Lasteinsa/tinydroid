#!/bin/bash
# pergi.sh <tinydroid binary> <image>: apps that go away and come back: what they have kept, and what the system tells them about their end.
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); N=0; F=0
ok() { if eval "$2"; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: $1"; tail -${L:-6} $T/log | cut -c1-200; fi; }
mkdir -p $T/d/data/app; cp target/suite.apk $T/d/data/app/
# accounts that an app keeps by itself, from one life to the next
own() { $B --sys $I --data $T/d --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Rekening%24Tetap;end' --script "wait 1500" > $T/log 2>&1; }
own; ok "nobody has signed in with the app" "grep -q 'accounts: 0$' $T/log"
own; ok "and then somebody has" "grep -q 'accounts: 1 Tetap Ada pass-w0rd \"é\" 77 t-1$' $T/log"
ok "nobody else can read them" "[ \$(stat -c %a $T/d/data/system/app-accounts) = 600 ]"
# the folder of an older version, which had other names: accounts, settings and the number of the device are the same. What only that version knew nobody says a word about, and nobody throws it away
(cd $T/d && mv data/system/app-accounts data/system/akun-aplikasi && rm -f data/system/seed data/system/prefs && printf %032d 7 > data/system/benih && printf 'google=1\ntoko=1\naman=1\n' > data/system/setelan && echo lama > data/system/akun); own
ok "what an older version has left" "grep -q 'accounts: 1 Tetap Ada ' $T/log && ! grep -qiE 'google|toko' $T/log && [ \"\$(grep -xE 'google=1|toko=1|safe=1' $T/d/data/system/prefs | sort | xargs) \$(cat $T/d/data/system/akun $T/d/data/system/seed | xargs)\" = 'google=1 safe=1 toko=1 lama $(printf %032d 7)' ]"
# an app that falls ends, even if what it fell with cannot be printed
$B --sys $I --data $T/e --log 4 --prop debug.fall=1 target/suite.apk --script "wait 6000; say still there" > $T/log 2>&1
ok "an app that falls ends" "grep -q '^exit 10' $T/log && ! grep -q 'still there' $T/log"
# somebody goes home and comes back: what an app has kept is there again, but for what cannot be read
$B --sys $I --data $T/f --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Ulang%24Sisa;end' --app target/suite.apk --script "wait 1500; key 3; wait 1000; app id.tinydroid.suite; wait 1500" > $T/log 2>&1
ok "a page comes back with what can be read" "grep -q 'sisa: 5 false text \[1, two\] false false ends 13$' $T/log && ! grep -q '^ *[0-9.]* Crash' $T/log"
$B --sys $I --data $T/g --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Ulang%24Bawah;end' --app target/suite.apk --script "wait 1500; key 3; wait 1000; app id.tinydroid.suite; wait 1500" > $T/log 2>&1
ok "and with it the page that is seen behind it" "[ \"\$(grep -oE '(below|above): .*' $T/log | paste -sd'|')\" = 'below: new|above: new|below: stopped|above: again|below: again' ]"
# an app that cannot live with what it has kept opens anew, once, and nobody is told that it has stopped
$B --sys $I --data $T/h --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Ulang%24Gagal;end' --app target/suite.apk --script "wait 1500; key 3; wait 1000; app id.tinydroid.suite; wait 3000; say still there" > $T/log 2>&1
ok "an app that falls when it is brought back opens anew" "[ \$(grep -c 'falls: again' $T/log) = 1 ] && [ \$(grep -c 'it opens anew' $T/log) = 1 ] && ! grep -q '^ *[0-9.]* Crash' $T/log && grep -q 'Open(\"/data/app/suite.apk\")' $T/log && grep -q 'still there' $T/log"
$B --sys $I --data $T/h --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Ulang%24Gagal;end' --app target/suite.apk --script "wait 1500" > $T/log2 2>&1
ok "and can ask why it ended" "grep -q 'falls: new ends$' $T/log && grep -q 'falls: again ends 13$' $T/log && grep -q 'falls: new ends 4 13$' $T/log2"
# an app that has all forgotten that it has stored ends with that, and begins the next time as if it had never been there
: > $T/log; for i in 1 2; do $B --sys $I --data $T/j --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Answers%24Forgets;end' --app target/suite.apk --script "until tinydroid.home 20000; until tinydroid.home 20000; say at home" >> $T/log 2>&1; done
ok "an app that forgets itself" "[ \$(grep -c 'forgets: new$' $T/log) = 2 ] && [ \$(grep -c 'forgets: ' $T/log) = 2 ] && [ \$(grep -c 'at home' $T/log) = 2 ] && [ ! -e $T/j/data/user/0/id.tinydroid.suite/files/note ]"
# what an app says before it closes can be read on the next screen, for as long as it wanted: there is something dark, and then no more
dot() { python3 -I -c 'import struct, sys, zlib; d = open(sys.argv[1], "rb").read(); w, n = struct.unpack(">I", d[16:20])[0], struct.unpack(">I", d[33:37])[0]; print(sum(zlib.decompress(d[41:41 + n])[1070 * (w * 4 + 1) + 1 + 360 * 4:][:3]) // 256)' $1; }
$B --sys $I --data $T/k --log 4 --open '/data/app/suite.apk intent:#Intent;component=id.tinydroid.suite/.Ulang%24Pamit;end' --app target/suite.apk --script "until tinydroid.home 9000; until tinydroid.home 9000; wait 300; shot $T/a.png; wait 4000; shot $T/b.png" > $T/log 2>&1
ok "the last words of an app" "[ \"\$(dot $T/a.png) \$(dot $T/b.png)\" = '0 2' ]"
# the name of an app on the home screen is in the language of the device, also if it came when that was another one
H=target/hello.apk; [ -f $H ] && [ -z "$(find tests/hello -newer $H -type f)" ] || bash tests/apk.sh tests/hello $H > /dev/null; mkdir -p $T/i/data/app; cp $H "$T/i/data/app/Hello World (1).APK"
name() { $B --sys $I --data $T/i --log 4 --locale $1 --script "until tinydroid.home 20000; wait 3000" >> $T/log 2>&1; sed -n 3p "$T/i/data/system/apps/data-app-Hello World (1).APK.txt"; }
ok "the home screen names an app in the language of the device" "[ \"\$(name en-US), \$(name id-ID), \$(name en-US)\" = 'Hello Tinydroid, Salam Tinydroid, Hello Tinydroid' ]"
$B --sys $I --data $T/i --log 4 --script "until tinydroid.home 20000; wait 500; app id.tinydroid.hello; until id.tinydroid.hello 20000" > $T/log 2>&1
ok "it opens, whatever its file is called" "grep -q 'Drawn(\"id.tinydroid.hello' $T/log"
rm -rf $T; echo "$N ok, $F failed"; [ $F = 0 ]
