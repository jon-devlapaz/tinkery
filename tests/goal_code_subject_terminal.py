"""Plain POSIX PTY, stub provider: a code-led outcome leads the goal line (round 8 and 9 dogfood)."""
from terminal_process import wait_deadline, wait_output
import fcntl, json, os, struct, tempfile, termios
import test_launch as subprocess
from pathlib import Path
from vt_screen import Screen
BINARY=Path(__file__).resolve().parents[1]/'target/debug/tinkery'
HOST='''#!/usr/bin/env python3
import json,sys
r=json.load(sys.stdin)
if r.get('kind')=='meaning-preservation':
 print(json.dumps(dict(missing=[],false_choice=False)));sys.exit(0)
if r.get('kind')=='question-continuity':
 print(json.dumps(dict(repeated=[])));sys.exit(0)
if r.get('kind')=='decision-review':
 print(json.dumps(dict(decisions=[])));sys.exit(0)
anchors=[dict(source=s['id'],quote=s['text'],occurrence=0) for s in r['sources']]
print(json.dumps(dict(parts=dict(who='colorama users',outcome='`init()` keeps ANSI colors when FORCE_COLOR is set',why='CI logs turn grey',done_when='FORCE_COLOR=1 python app.py | cat keeps the escape codes'),open=[],supports=anchors,misfits=[],questions=[],alternatives=[])))
'''
def journey(width,height):
 with tempfile.TemporaryDirectory(prefix='tinkery-code-subject-pty-') as directory:
  cwd=Path(directory);host=cwd/'pi';host.write_text(HOST);host.chmod(0o755)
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
   os.write(master,b'1');await_text('FORCE_COLOR is set, for colorama users')
   # Before the fix the who and the outcome ran together as one clause.
   assert 'colorama users `init()`' not in joined() and 'Colorama users `init()`' not in joined(),screen.text()
   assert '`init()` keeps ANSI colors' in joined(),screen.text()
   print(json.dumps(dict(width=width,height=height,journey='code-led goal line',provider='stub')))
  finally:
   if process.poll() is None:process.kill();process.wait()
   os.close(master);os.close(slave)
for size in [(100,30),(160,40)]:journey(*size)
