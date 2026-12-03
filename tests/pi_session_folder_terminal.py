"""Plain POSIX PTY, stub provider: a Pi session folder that cannot be made spends no response (round 15 dogfood)."""
from terminal_process import wait_deadline, wait_output
import fcntl, json, os, struct, tempfile, termios
import test_launch as subprocess
from pathlib import Path
from vt_screen import Screen
BINARY=Path(__file__).resolve().parents[1]/'target/debug/tinkery'
HOST='#!/bin/sh\necho TEST host must not run >&2\nexit 9\n'
def journey(width,height):
 with tempfile.TemporaryDirectory(prefix='tinkery-pi-folder-pty-') as directory:
  cwd=Path(directory);host=cwd/'pi';host.write_text(HOST);host.chmod(0o755)
  master,slave=os.openpty();fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack('HHHH',height,width,0,0));screen=Screen(width,height)
  # TMPDIR names a folder that does not exist, so Pi's session folder cannot be made.
  env=subprocess.environment({**os.environ,'TERM':'xterm-256color','TMPDIR':str(cwd/'TEST-missing-tmp')})
  process=subprocess.Popen([str(BINARY),'--shape-pi','--shape-budget','8','--record-root',str(cwd/'TEST-records'),'--model','test/model','--pi-command',str(host)],stdin=slave,stdout=slave,stderr=slave,cwd=cwd,env=env)
  def joined():return ' '.join(screen.text().split())
  def await_text(text,timeout=10):
   deadline=wait_deadline(timeout)
   for returncode in wait_output(master,process,screen.feed,deadline):
    if text in joined() and not screen.synchronized:return
    if returncode is not None:break
   raise AssertionError(f'Missing {text!r}:\n{screen.text()}')
  try:
   await_text("What's on your mind?")
   os.write(master,b'TEST keep a cache warm.');await_text('keep a cache warm.')
   os.write(master,b'\x1b[13;9u');await_text('1 Clarify into a goal')
   os.write(master,b'1');await_text("Cannot prepare Pi's session folder")
   # Before the fix the header read 7 responses left although no model ran.
   assert '8 responses left' in joined(),screen.text()
   print(json.dumps(dict(width=width,height=height,journey='pi session folder',provider='stub',calls=0)))
  finally:
   if process.poll() is None:process.kill();process.wait()
   os.close(master);os.close(slave)
for size in [(80,24),(100,30)]:journey(*size)
