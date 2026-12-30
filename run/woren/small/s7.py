"""Class variables of two classes with one name: python3 small/s7.py SERVER 9.0,9.1"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
k=lambda n,use=1:'oo::class create %s {\n initialise {variable stat 7}\n%s}\n'%(n,' method shared {} {classvariable stat; puts $stat}\n' if use else '')
D='oo::define A method late {} {after 0 {puts x}}\n'
add('one',k('A')+'[A new] shared\n','stat')
add('two',k('A')+k('B')+'[A new] shared\n[B new] shared\n','stat')
add('two-unused',k('A',0)+k('B')+'[B new] shared\n','stat')
add('two-define',k('A',0)+D+k('B')+'[B new] shared\n','stat')
add('two-code',k('A',0)+D.replace('{puts x}','[namespace code {my Hid}]')+k('B')+'[B new] shared\n','stat')
add('two-code-used',k('A')+D.replace('{puts x}','[namespace code {my Hid}]')+k('B')+'[A new] shared\n[B new] shared\n','stat')
if __name__=='__main__':main()
