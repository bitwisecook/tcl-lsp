import sys,os,time;from lsp import *
b=sys.argv[1];d=os.path.realpath(sys.argv[2]);f=sys.argv[3];t=open(d+'/'+f).read();s=S(b,d,{'dialect':'tcl9.0'});s.open(f,t);s.settle(f,30);time.sleep(.5)
for l,c in(x.split(',') for x in sys.argv[4:]):
    r=s.rq('textDocument/hover',{'textDocument':{'uri':s.u(f)},'position':{'line':int(l),'character':int(c)}});print(l,c,repr(str(r and r.get('contents',r)))[:330])
s.close()
