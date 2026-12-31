# p12.sh SHA NAME OLD: everything PR 12 touches
S=$1; N=$2; O=$3; cd ~/src/tcl-lsp-steward; nice bash mk.sh $S $N -p tcl-lsp-server -p tcl-vm-cli; echo P12BUILT
cd /tmp/steward-sets/run/rep12; for q in qf qf2 qf3 qf4; do python3 $q.py $N; done; echo P12EDITS
cd ../rep13; python3 br.py $N $O r227; python3 b2.py r227 $N; echo P12BR
cd ..; export PATH=~/src/tcl-lsp-steward/bin:$PATH LANG=C.UTF-8 ROOT=/tmp/steward-sets J=6
(cd rep10; python3 rep.py $N $O | cut -c1-300); (cd rep11; python3 rep.py $N $O | cut -c1-300); (cd fp14; python3 fp.py $N $O r227; python3 miss.py $N r227)
timeout 900 python3 /tmp/steward-hang.py $N 20 2>/dev/null | tail -2; echo P12END
