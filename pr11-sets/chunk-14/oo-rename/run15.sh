cd /tmp/oo
M=/home/user/w3369/tmp/tcllib-2.0/modules
python3 tl.py /tmp/sh/lsp-p7 /tmp/sh/lsp-n15 $M 5 28 > tl15.txt 2>&1 &
python3 tl.py /tmp/sh/lsp-p7 /tmp/sh/lsp-n15 $M 12 99 oo > tlo15.txt 2>&1
wait
bash run6.sh /tmp/sh/lsp-n15 n15
