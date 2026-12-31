# run.sh NAME SERVER RELEASES LANG: all programs of issues.py; result in /tmp/qf/NAME.jsonl
cd "$(dirname "$0")"; export PATH=/tmp/bin:$PATH OUT=/tmp/qf/$1.jsonl J=${J:-3} LANG_ID=$4
python3 qlib.py $2 $3 issues ${5:-.} > /tmp/qf/$1.txt 2>&1; echo DONE >> /tmp/qf/$1.txt
