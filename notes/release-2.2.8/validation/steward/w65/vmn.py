import re,subprocess,os
V='/tmp/claude-0/s/297483460055/scratchpad/w71/tclvm-d359562a5'
def run(c):
    try:r=subprocess.run(c,capture_output=True,text=True,timeout=10);return (r.stdout+(' ERR '+r.stderr.split('\n')[0] if r.returncode else '')).strip().replace('\n','/')[:160]
    except subprocess.TimeoutExpired:return 'TIMEOUT'
for i in (3376,3377,3378,3379,3380):
    b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
    print('####',i,'\n'.join(l for l in b.split('\n') if l.strip())[:900])
    for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):
        f=f'q{i}_{n}.tcl';open(f,'w').write(m+'\n')
        if i<3380:print('  >>',i,n,'tclsh',run(['tclsh8.6',f]),'| vm',run([V,'--tcl-version','8.6',f]))
        else:
            o=subprocess.run([V.replace('tclvm','tcl'),'minify','--dialect','tcl8.6',f],capture_output=True,text=True).stdout;open('q.o','w').write(o);print('  >>',i,n,run(['tclsh8.6',f]),'| min',run(['tclsh8.6','q.o']))
