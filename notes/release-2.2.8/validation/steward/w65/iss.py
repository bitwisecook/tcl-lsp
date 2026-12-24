import re,subprocess,sys
sys.path.insert(0,'/tmp/claude-0/s/297483460055/scratchpad/w3298')
from val import go
b=subprocess.run(['gh','api','repos/bitwisecook/tcl-lsp/issues/3361','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
P={f'3361.{n}':m for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1)}
P['3337']='array set a {1 one}\nproc p {} {global a\nset k 1\nreturn $a($k)\nreturn $k}\nputs [p]'
P['3337l']='proc p {} {set a(1) one\nset k 1\nreturn $a($k)\nreturn $k}\nputs [p]'
go(P,sys.argv[1:],('8.6','9.0'))
