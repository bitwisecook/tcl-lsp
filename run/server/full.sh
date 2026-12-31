# full.sh SHA NAME OLD: build a head clean of 10 with both runtimes, run every set
S=$1; N=$2; O=$3; R=$HOME/src/tcl-lsp-steward; cd $R; bash mk.sh $S $N -p tcl-lsp-server -p tcl-vm-cli
(cd build/runtime/rust && TCL_TOMMATH_DIR=$R/tcl/src-9-0-5/libtommath PATH=$HOME/.cargo/bin:$PATH MBX_DISABLE=1 CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=/tmp/tcl-lsp-steward-target/rs nice cargo build --release --example run_script 2>&1 | tail -1); cp /tmp/tcl-lsp-steward-target/rs/release/examples/run_script bin/run_script-$N; echo BUILT
export PATH=$R/bin:$PATH LANG=C.UTF-8 ROOT=/tmp/steward-sets J=6
cd /tmp/steward-sets/run; python3 rep9/rep.py $N $O | cut -c1-300; timeout 1500 python3 nw.py $N $O | tail -5 | cut -c1-600; python3 iw.py $N | cut -c1-300; echo NEWDONE
python3 allw.py $N $O > /tmp/steward-tl-$N.txt 2>&1; tail -2 /tmp/steward-tl-$N.txt | cut -c1-600; echo TLDONE
cd wret; python3 r7.py $N | cut -c1-1500; python3 r6.py $N | cut -c1-400; for q in p r; do python3 $q.py $N | tail -4 | cut -c1-600; done; python3 two.py r.py $N | tail -4 | cut -c1-600; echo RETDONE
cd ../wtoo; for v in 8.6 9.0; do python3 p.py $N $v | head -1 | cut -c1-300; done
cd ../wlist; KNOWN=1 BIN=$R/bin python3 p.py 8.6 $N $O j9 | tail -6 | cut -c1-600
cd /tmp/steward-k10t; for g in abc -glob; do python3 sw.py $N $O 8.6 $g | cut -c1-600; done; python3 tlopt.py $N $O $R/tcllib-src $R/tcl/src-9-0-5 | cut -c1-900; python3 fmt.py $N $O $R/tcllib-src | cut -c1-600; echo OPTDONE
cd /tmp/steward-sets; bash check.sh $N $O; echo END
