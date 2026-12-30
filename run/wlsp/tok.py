import sys,os,time;from lsp import *
b,d,f=sys.argv[1:4];d=os.path.realpath(d);t=open(d+'/'+f).read();s=S(b,d,{'dialect':sys.argv[4] if len(sys.argv)>4 else 'tcl9.0','features':{'semanticTokens':True}});leg=s.caps['capabilities']['semanticTokensProvider']['legend'];s.open(f,t);s.settle(f,30);time.sleep(.3)
r=s.rq('textDocument/semanticTokens/full',{'textDocument':{'uri':s.u(f)}});D=r['data'];L=t.split('\n');l=c=0
for i in range(0,len(D),5):
    a,x,n,ty,m=D[i:i+5];l+=a;c=x if a else c+x;print(l+1,L[l][c:c+n],leg['tokenTypes'][ty],[q for j,q in enumerate(leg['tokenModifiers']) if m>>j&1])
s.close()
