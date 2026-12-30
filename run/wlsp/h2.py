import sys,os,time,json;from lsp import *
d=os.path.realpath('../w3544/pk3');s=S('rea95',d,{'dialect':'tcl9.0','features':{'hover':True}});f='b.tcl';t=open(d+'/'+f).read();s.open(f,t);s.settle(f,30)
print(s.rq('textDocument/hover',{'textDocument':{'uri':s.u(f)},'position':{'line':0,'character':2}}));print(s.u(f));s.close()
