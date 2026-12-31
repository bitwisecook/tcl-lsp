S=171cd3f0417929366df68a455ad2b93a2590aeb1; R=~/src/tcl-lsp-steward; cd $R/build; git fetch -q origin rust; cd ..
bash /tmp/steward-full.sh $S m32 j9
cd /tmp/steward-sets/run; export PATH=$R/bin:$PATH LANG=C.UTF-8 ROOT=/tmp/steward-sets J=6
(cd rep10; python3 rep.py m32 j9 | cut -c1-300); (cd rep11; python3 rep.py m32 j9 | cut -c1-300); (cd fp14; python3 fp.py m32 j9 r227; python3 miss.py m32 r227); echo REPDONE
timeout 900 python3 /tmp/steward-hang.py m32 40 2>/dev/null | tail -2; timeout 60 python3 /tmp/steward-cw.py m32; python3 /tmp/steward-rf.py m32
cd rep10; for d in /tmp/steward-tf $R/tcllib-src/examples $R/tcl/src-9-0-5/tools; do timeout 900 python3 /tmp/steward-ws2.py $d 400 m32 j9 | cut -c1-250 | head -6; done; echo WSDONE
git -C /tmp/steward-jb switch -q --detach $S && cd /tmp/steward-jb/editors/jetbrains && rm -rf /tmp/steward-jb/editors/jetbrains/build/test-results && JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64 nice ./gradlew --no-daemon test 2>&1 | tail -6
python3 - <<"P"
import glob,xml.etree.ElementTree as E
t=[E.parse(p).getroot() for p in glob.glob("/tmp/steward-jb/editors/jetbrains/build/test-results/test/*.xml")]
print("jetbrains suites",len(t),*(f"{k} {sum(int(x.get(k)) for x in t)}" for k in ("tests","failures","errors","skipped")))
P
echo ALLEND
