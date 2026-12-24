import re,subprocess,sys
sys.path.insert(0,'/tmp/claude-0/s/297483460055/scratchpad/w3298')
from val import go
P={}
for i in sys.argv[1].split(','):
    b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
    print('####',i,'\n'.join(l for l in b.split('\n') if l.strip())[:1300])
    for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):P[f'{i}.{n}']=m
go(P,sys.argv[2:],('8.6','9.0'))
