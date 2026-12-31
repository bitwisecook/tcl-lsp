cd /tmp/oo
while pgrep -f runp.sh >/dev/null; do sleep 2; done
J=4 python3 procgen.py /tmp/sh/lsp-p7 8.6 > p86b.txt 2>&1
