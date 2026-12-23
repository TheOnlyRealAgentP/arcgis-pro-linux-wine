#!/bin/bash
# Acceptance test on a hidden desktop. Usage: S=/scratch/dir R=/path/to/arcgis-native accept.sh NAME switch|stress SECONDS
# Needs a project folder with several view tabs at $R/test/project, mutter and ImageMagick. Set
# ARCGIS_TEST_PROJECT to the project's name and APRX to its path in that folder (Windows style).
set -u; export S R ARCGIS_TEST_PROJECT=${ARCGIS_TEST_PROJECT:-TestProject}; export APRX=${APRX:-$ARCGIS_TEST_PROJECT.aprx}
N=$1; SC=$2; SECS=$3; D=$S/acc-$N; rm -rf "${D:?}" "$R/test/${N:?}"; mkdir -p $D $R/test/$N; cp -a --reflink=always $R/prefix-3.8 $R/test/$N/prefix-3.8; C=$R/test/$N/prefix-3.8/drive_c; cp -a --reflink=always $R/test/project $C/testproject; cp $R/tools/lab/{wd,open,stress,switch}.py $C/
export R ARCGIS_HOME=$R/test/$N D C SC SECS S; cat > $D/in.sh <<'IN'
[ "$DISPLAY" = :0 ] && exit 1
${SHELLBIN:-~/.local/bin/arcgis-shell} run "C:\\testproject\\$APRX" >$D/run.out 2>&1 &
export WINEPREFIX=$ARCGIS_HOME/prefix-3.8 WINEDEBUG=-all WINEDLLOVERRIDES=winemenubuilder.exe=d; PY="$C/Program Files/ArcGIS/Pro/bin/Python/envs/arcgispro-py3/python.exe"
timeout 75 wine "$PY" 'C:\open.py'; sleep 25; W=$(python3 $R/tools/lab/list-windows.py | awk "/'$ARCGIS_TEST_PROJECT'/{print \$1;exit}")
python3 $R/tools/lab/black-detector.py $W $SECS & J=$!; timeout 80 wine "$PY" "C:\\$SC.py" 7; wait $J; import -window $W -resize 1100x $D/end.png; ~/.local/bin/arcgis-shell stop
IN
timeout 170 dbus-run-session -- mutter --headless --wayland --virtual-monitor 1920x1080 -- bash $D/in.sh >$D/out 2>/dev/null
echo "=== $N"; cat $D/out; G=$(ls $ARCGIS_HOME/logs/run-*.log); echo "lost/crash: $(grep -cE 'vr -4|DEVICE_LOST|c0000005|c0000602' $G)"; grep -hoE 'Intel\(R\) Graphics \(RPL-P\):|GeForce RTX 4060M:' $G | sort -u
