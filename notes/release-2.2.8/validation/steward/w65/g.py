import re,subprocess
V='/tmp/claude-0/s/297483460055/scratchpad/w71/tclvm-69c12becb'
def run(c):
    try:r=subprocess.run(c,capture_output=True,text=True,timeout=15);return (r.stdout+' ERR '+r.stderr.split('\n')[0] if r.returncode else r.stdout).strip().replace('\n','/')[:140]
    except subprocess.TimeoutExpired:return 'TIMEOUT'
for i in (3361,3362,3363,3364):
    b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
    print('####',i,'\n'.join(l for l in b.split('\n') if l.strip())[:1500])
    if i>3361:
        for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):
            open('t.tcl','w').write(m+'\n');print('  >>',i,n,'tclsh',run(['tclsh8.6','t.tcl']),'| vm',run([V,'--tcl-version','8.6','t.tcl']))
