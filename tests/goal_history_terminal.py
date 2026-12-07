"""Two confirmed goals in one real CLI process; fake Pi and isolated TEST roots only."""
from terminal_process import wait_deadline, wait_output
import fcntl, json, os, struct, tempfile, termios
import test_launch as subprocess
from pathlib import Path
from vt_screen import Screen
REPO=Path(__file__).resolve().parents[1]
BINARY=REPO/'target/debug/tinkery'
HOST='''#!/usr/bin/env python3
import json,sys,pathlib
r=json.load(sys.stdin)
_print = print
def print(text='', *args, **kwargs):  # TEST: who and why quote the words, as a live reply must
    try:
        value = json.loads(text)
    except (TypeError, ValueError):
        value = None
    if isinstance(value, dict) and 'parts' in value and 'quotes' not in value:
        words = r['sources'][0]['text'].strip()[:40]
        value['quotes'] = dict(who=words, why=words)
        text = json.dumps(value)
    _print(text, *args, **kwargs)
if '--session-dir' in sys.argv:
 d=pathlib.Path(sys.argv[sys.argv.index('--session-dir')+1])
 (d/'TEST.jsonl').write_text(json.dumps(dict(type='session',id='TEST'))+'\\n'+json.dumps(dict(type='message',message=dict(role='assistant',stopReason='stop',content='TEST-think-transcript-body')))+'\\n')
with pathlib.Path('calls.jsonl').open('a') as f:f.write(json.dumps(r)+'\\n')
if r.get('kind')=='decision-review':
 decisions=r.get('decisions',[])
 if not decisions:print('{"decisions":[]}');sys.exit(0)
 reply=[]
 for i,d in enumerate(decisions):
  reply.append(dict(part=d['part'],text=d['text'],answers=d['answers'],question=d.get('question','May refusals show private text?'),covers=[i]))
 print(json.dumps(dict(decisions=reply)));sys.exit(0)
marker=r['sources'][0]['text']
choices=[]
if len(r['sources'])==1:
 choices=[dict(part='must_not',text='Private text',answers=['omit','include'],question='May refusals show private text?')]
 if marker=='BRAVO':choices.append(dict(part='must_not',text='Uploads',answers=['local','cloud'],question='May logs upload?'))
print(json.dumps(dict(parts=dict(who='I',outcome='finish '+marker,why='the work is stuck',done_when='tests pass for '+marker),decisions=choices,questions=[])))
'''
import session_fixture as fixture

def helper(*args):
 if args[0]=='init':return {'session':str(fixture.create(args[2]))}
 return getattr(fixture, {'read':'load'}.get(args[0],args[0]))(*args[1:])
def journey(w,h,home):
 with tempfile.TemporaryDirectory(prefix='tinkery-TEST-goal-history-') as directory:
  cwd=Path(directory);root=cwd/'TEST-sessions';records=cwd/'TEST-records';host=cwd/'pi';host.write_text(HOST);host.chmod(0o755)
  master,slave=os.openpty();fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',h,w,0,0));screen=Screen(w,h)
  p=subprocess.Popen([str(BINARY),*(['--home'] if home else []),'--shape-pi', '--shape-budget', '64','--model','test/model','--pi-command',str(host),'--seed-session-root',str(root),'--record-root',str(records)],stdin=slave,stdout=slave,stderr=slave,cwd=cwd,env=subprocess.environment({**os.environ,'TERM':'xterm-256color'}))
  def drain(until,timeout=20):
   end=wait_deadline(timeout)
   for returncode in wait_output(master, p, screen.feed, end):
    if not screen.synchronized and until(screen.text()):return
    if returncode is not None:break
   # The binary can exit between the check above and poll(); look once more before failing.
   if not screen.synchronized and until(screen.text()):return
   raise AssertionError(screen.text())
  def send(keys,text):os.write(master,keys);drain(lambda s:text in s)
  def right():return ' '.join(' '.join(l[w*48//100+2:].split()) for l in screen.text().splitlines())
  def review():send(b'\x1bOP','Review the goal');send(screen.pick('Review the goal'),'You are confirming')
  def confirm():
   review();send(b'confirm\r','Saved.')
  try:
   if home:send(b'1',"What's on your mind?")
   else:drain(lambda s:"What's on your mind?" in s)
   send(b'ALPHA','ALPHA');send(b'\x1bOQ','1  Clarify into a goal');send(b'1','May refusals show private text?')
   send(b'omit','omit');send(b'\x1bOQ',"Ready for your review")
   confirm()
   alpha_file=next(records.glob('*.json'));alpha_bytes=alpha_file.read_bytes();alpha=json.loads(alpha_bytes)
   assert sum(c['check']=='structure-spans-history' for c in alpha['checks'])==2,alpha['checks']
   send(b'\x1b','1  think');send(b'1',"What's on your mind?")
   send(b'BRAVO','BRAVO');send(b'\x1bOQ','1  Clarify into a goal');send(b'1','May refusals show private text?')
   review()
   assert right().count('May refusals show private text?')==1,right()
   assert right().count('Open decision: Private text')==0,right()
   assert 'Open decision: Uploads' in right(),right()
   send(b'confirm\r','Saved.')
   found=list(records.glob('*.json'));assert len(found)==2,'Second visit lost record setting'
   bravo_file=next(f for f in found if f!=alpha_file);bravo_text=bravo_file.read_text();bravo=json.loads(bravo_text)
   assert 'ALPHA' not in bravo_text,'Prior goal leaked into the second think record'
   assert sum(c['check']=='structure-spans-history' for c in bravo['checks'])==1,bravo['checks']
   assert bravo['turns'][0]['text']=='BRAVO'
   ledger=helper('read',root/bravo['seed_me_session'])
   origin=next(n for n in ledger['nodes'] if n['id']==ledger['origin'])
   context=json.loads(origin['evidence'][-1]['observed'])
   assert ledger['goal']==bravo['goal']
   assert len(context['decisions'])==2 and len(context['unresolved'])==1
   assert context['unresolved_notes']==['Open decision: Uploads (local / cloud)'],context
   assert not (root/bravo['seed_me_session']/'seed-contract.md').exists()
   send(b'\x1b','1  think');os.write(master,b'q');drain(lambda s:p.poll() is not None);assert p.returncode==0
   assert alpha_file.read_bytes()==alpha_bytes,'Starting a new goal changed the older record'
   for session in root.iterdir():assert not (session/'viewer.json').exists()
   calls=[json.loads(l) for l in (cwd/'calls.jsonl').read_text().splitlines()]
   assert len(calls)==6,'Navigation or confirmation launched extra provider calls'
   # Each visit keeps its own Pi sessions under the record root; its record and trace name only those.
   visits={alpha['transcripts'],bravo['transcripts']}
   assert len(visits)==2 and {Path(v).parent for v in visits}=={Path('transcripts')},visits
   assert sorted(p.name for p in (records/'transcripts').iterdir())==sorted(Path(v).name for v in visits)
   kept={v:sorted((records/v).glob('pi-*/TEST.jsonl')) for v in visits}
   assert sum(len(k) for k in kept.values())==6 and all(kept.values()),kept
   def think_lines(rec,at):
    out=subprocess.run([str(BINARY),'--record-root',str(at),'seed','trace',str(root/rec['seed_me_session'])],cwd=cwd,env=subprocess.environment(),capture_output=True,text=True)
    assert out.returncode==0,out.stderr
    return out,[l for l in map(json.loads,out.stdout.splitlines()) if (l['stage'],l['name'])==('think','model transcript')]
   for rec in (alpha,bravo):
    out,think=think_lines(rec,records)
    assert [l['source']['path'] for l in think]==[str(k) for k in kept[rec['transcripts']]],think
    assert all(l['kind']=='event' and l['actor']=='model' for l in think),think
    assert 'TEST-think-transcript-body' not in out.stdout,'a transcript body reached the trace'
    assert ('ALPHA' in out.stdout)==(rec is alpha),'a trace showed another visit'
   # A moved record root still links its transcripts; a record naming a path outside its root links none.
   moved=cwd/'TEST-moved-records';records.rename(moved)
   _,think=think_lines(alpha,moved)
   assert [l['source']['path'] for l in think]==[str(moved/k.relative_to(records)) for k in kept[alpha['transcripts']]],think
   for outside in [str(moved/alpha['transcripts']),'../'+alpha['transcripts']]:
    edited=dict(alpha,transcripts=outside);(moved/alpha_file.name).write_text(json.dumps(edited))
    _,think=think_lines(alpha,moved)
    assert [l['kind'] for l in think]==['unknown'],(outside,think)
   (moved/alpha_file.name).write_bytes(alpha_bytes);moved.rename(records)
   print(json.dumps(dict(width=w,height=h,entry='home' if home else 'standalone',provider='stub',journey='two goals/first refined/record isolation/linked decision once/distinct same-part decision retained/record folder/viewer stop',confirmed_goals=2)))
  finally:
   if p.poll() is None:p.kill();p.wait()
   os.close(master);os.close(slave)
for home in [False,True]:
 for size in [(80,24),(100,30),(160,40),(320,40)]:journey(*size,home)
