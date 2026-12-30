import sys,os,time;from lsp import *
b,d,f=sys.argv[1:4];d=os.path.realpath(d);s=S(b,d,{'dialect':'tcl'+(sys.argv[4] if len(sys.argv)>4 else '8.6')});s.open(f,open(d+'/'+f).read());time.sleep(6)
for n in s.notes:
    if n['method']=='textDocument/publishDiagnostics':print(b,n['params']['uri'].split('/')[-1],n['params'].get('version'),[(x.get('code'),x['range']['start']['line']+1,x['range']['start']['character']+1) for x in n['params']['diagnostics']])
s.close()
