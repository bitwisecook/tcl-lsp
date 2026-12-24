# usage: load.sh NAME... ; loads each NAME.irul alone as /Common/tl228_NAME, prints result, its log lines
cd "$(dirname "$0")"
tar cf - "${@/%/.irul}" | ssh -F ssh_config lab3 'rm -rf /var/tmp/tl228 && mkdir -p /var/tmp/tl228 && tar xf - -C /var/tmp/tl228 2>/dev/null'
ssh -F ssh_config lab3 "bash -s $*" <<'R'
cd /var/tmp/tl228
for n in "$@"; do
  { echo "ltm rule /Common/tl228_$n {"; cat $n.irul; echo "}"; } > $n.conf
  L=$(wc -l < /var/log/ltm)
  echo "== $n"; tmsh load sys config merge file /var/tmp/tl228/$n.conf 2>&1 | grep -v '^Loading\|^  /var/tmp' ; echo "rc=${PIPESTATUS[0]}"
  sleep 3; tail -n +$((L+1)) /var/log/ltm | grep -E "tl228_$n|Rule" | sed 's/^.*Rule/Rule/' | sort | uniq -c
done
R
