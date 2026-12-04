"""Plain POSIX PTY, stub provider: the outcome is the goal's headline and who has its own For line
(round 8, 9, 12 and 16 dogfood; the operator asked for two parts, never one joined sentence)."""
from terminal_process import wait_deadline, wait_output
import fcntl, json, os, struct, tempfile, termios
import test_launch as subprocess
from pathlib import Path
from vt_screen import Screen
BINARY=Path(__file__).resolve().parents[1]/'target/debug/tinkery'
HOST='''#!/usr/bin/env python3
import json,sys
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
open(sys.argv[0]+'.argv','a').write(json.dumps(sys.argv)+chr(10))
if r.get('kind')=='meaning-preservation':
 print(json.dumps(dict(missing=[],false_choice=False)));sys.exit(0)
if r.get('kind')=='question-continuity':
 print(json.dumps(dict(repeated=[])));sys.exit(0)
if r.get('kind')=='decision-review':
 print(json.dumps(dict(decisions=[])));sys.exit(0)
anchors=[dict(source=s['id'],quote=s['text'],occurrence=0) for s in r['sources']]
print(json.dumps(dict(parts=dict(who='colorama users',outcome=OUTCOME,why='CI logs turn grey',done_when='FORCE_COLOR=1 python app.py | cat keeps the escape codes'),open=[],supports=anchors,misfits=[],questions=[],alternatives=[])))
'''
def journey(width,height,outcome,line,glued):
 with tempfile.TemporaryDirectory(prefix='tinkery-code-subject-pty-') as directory:
  cwd=Path(directory);host=cwd/'pi';host.write_text(HOST.replace('OUTCOME',repr(outcome)));host.chmod(0o755)
  master,slave=os.openpty();fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',height,width,0,0));screen=Screen(width,height)
  process=subprocess.Popen([str(BINARY),'--shape-pi','--shape-budget','8','--record-root',str(cwd/'TEST-records'),'--model','test/model','--pi-command',str(host)],stdin=slave,stdout=slave,stderr=slave,cwd=cwd,env=subprocess.environment({**os.environ,'TERM':'xterm-256color'}))
  def joined():return ' '.join(screen.text().split())
  def await_text(text,timeout=10):
   deadline=wait_deadline(timeout)
   for returncode in wait_output(master,process,screen.feed,deadline):
    if text in joined() and not screen.synchronized:return
    if returncode is not None:break
   raise AssertionError(f'Missing {text!r}:\n{screen.text()}')
  try:
   await_text("What's on your mind?")
   os.write(master,b'colorama init() eats colors in CI.');await_text('eats colors in CI.')
   os.write(master,b'\x1b[13;9u');await_text('1 Clarify into a goal')
   os.write(master,b'1');await_text(line);await_text('For: colorama users.')
   # Before the split, who and the outcome ran together as one clause.
   assert glued not in joined() and glued.capitalize() not in joined(),screen.text()
   assert ', for colorama users' not in joined(),screen.text()
   argv=json.loads(Path(str(host)+'.argv').read_text().splitlines()[0])
   prompt=argv[argv.index('--system-prompt')+1]
   assert 'Tinkery shows who on its own For line below it' in prompt,prompt[:200]
   print(json.dumps(dict(width=width,height=height,journey=line,provider='stub')))
  finally:
   if process.poll() is None:process.kill();process.wait()
   os.close(master);os.close(slave)
CASES=[('`init()` keeps ANSI colors when FORCE_COLOR is set','`init()` keeps ANSI colors when FORCE_COLOR is set.','colorama users `init()`'),
 ('a forced color stays in CI logs','A forced color stays in CI logs.','colorama users a forced'),
 ('keep ANSI colors in CI logs','Keep ANSI colors in CI logs.','colorama users keep')]
for size in [(100,30),(160,40)]:
 for case in CASES:journey(*size,*case)
