"""Isolated Win32 test. Never click Sync with an output selected."""
import os
import struct
import subprocess
import sys
import tempfile
import time
from ctypes import (
    byref,
    c_int,
    c_size_t,
    c_ssize_t,
    c_uint,
    c_wchar_p,
    create_string_buffer,
    windll,
)
from ctypes import c_void_p as PTR
from ctypes.wintypes import RECT
from pathlib import Path

# Profile key and folder read by Prisme, as in src/cooling.rs.
ROOT = "FanControl"
CONFIG = rf"C:\Program Files (x86)\{ROOT}\Configurations"

u=windll.user32
g=windll.gdi32
u.SetProcessDPIAware()

def define(lib, name, restype, *args):
    f=getattr(lib, name)
    f.restype=restype
    f.argtypes=list(args)
    return f

find=define(u,"FindWindowW",PTR,c_wchar_p,c_wchar_p)
child=define(u,"GetDlgItem",PTR,PTR,c_int)
send=define(u,"SendMessageW",c_ssize_t,PTR,c_uint,c_size_t,c_ssize_t)
show=define(u,"ShowWindow",c_int,PTR,c_int)
visible=define(u,"IsWindowVisible",c_int,PTR)
def wait_for(test):
    for _ in range(100):
        value=test()
        if value:return value
        time.sleep(.05)
    raise TimeoutError("Window is unresponsive")

def client_bgrx(h, flags=3):
    rect=RECT()
    assert u.GetClientRect(PTR(h),byref(rect))
    w,b=rect.right,rect.bottom
    canvas=define(u,"GetDC",PTR,PTR)(h)
    copy=define(g,"CreateCompatibleDC",PTR,PTR)(canvas)
    bmp=define(g,"CreateCompatibleBitmap",PTR,PTR,c_int,c_int)(canvas,w,b)
    select=define(g,"SelectObject",PTR,PTR,PTR)
    old=select(copy,bmp)
    try:
        assert u.PrintWindow(PTR(h),PTR(copy),flags)
        select(copy,old)
        info=create_string_buffer(struct.pack("<IiiHHIIiiII",40,w,-b,1,32,0,0,0,0,0,0))
        raw=create_string_buffer(w*b*4)
        assert g.GetDIBits(PTR(copy),PTR(bmp),0,b,raw,info,0)==b
        return w,b,raw.raw
    finally:
        select(copy,old)
        g.DeleteObject(PTR(bmp))
        g.DeleteDC(PTR(copy))
        u.ReleaseDC(PTR(h),PTR(canvas))

def picture(h, name):
    from PIL import Image
    w,b,raw=client_bgrx(h)
    im=Image.frombytes("RGB",(w,b),raw,"raw","BGRX")
    assert len(im.getcolors(w*b))>100
    path=Path(tempfile.gettempdir())/f"prisme-{os.getpid()}-{name}.png"
    im.save(path)
    print(str(path))


def check(program):
    from studio_windows import button, enabled, title
    from test_studio import details, exists, no_frames, post, press, process
    class_name = ("PrismeLabIsolated" if "PrismeLabIsolated".encode("utf-16-le")
                  in program.read_bytes() else "PrismeAuroraLocal")
    win=lambda:find(class_name,None)
    if win():
        raise RuntimeError("The program under test is already running.")
    with tempfile.TemporaryDirectory(prefix="Prisme-accueil-") as folder:
        data = Path(folder) / "Prisme"
        data.mkdir()
        (data / "langue.txt").write_text("fr", encoding="utf-8")
        env=dict(os.environ,LOCALAPPDATA=folder)
        app=subprocess.Popen([str(program.resolve())],env=env,
                             creationflags=subprocess.CREATE_NO_WINDOW)
        ours=None
        try:
            h=wait_for(win)
            assert process(h)==app.pid
            ours=h
            wait_for(lambda: visible(h) and child(h,17))
            time.sleep(.6)
            for control in (15,16,17,18,400,405,406,921,22):
                button(h,control)
            assert no_frames(h)
            press(h,23)
            for control in (10,80,84,86,474,958,959):
                button(h,control)
            assert not enabled(child(h,86))
            press(h,10,10,474,473,20,16)
            wait_for(lambda:"Reprendre" in title(button(h,16)))
            # Only generated scenes may be captured in the lab.
            if "--images" in sys.argv:
                press(h,21,1001)
                time.sleep(.6)
                assert "Aurore boréale" in details(h)
                press(h,20)
                picture(h,"pause")
            press(h,16)
            wait_for(lambda:"Pause" in title(button(h,16)))
            press(h,15)
            if "--images" in sys.argv:
                time.sleep(.8)
                assert "Aurore boréale" in details(h)
                picture(h,"aube")
            show(h,6)
            wait_for(lambda:not visible(h))
            send(h,0x8004,1,0x202)
            wait_for(lambda:visible(h))
            show(h,6)
            wait_for(lambda:not visible(h))
            subprocess.run([str(program.resolve())],env=env,
                           creationflags=subprocess.CREATE_NO_WINDOW,timeout=5,check=True)
            wait_for(lambda:visible(h))
            assert win()==h and process(h)==app.pid
            print("OK · controls, inventory, pause, resume, refresh, tray and single instance")
        finally:
            if ours and app.poll() is None and process(ours)==app.pid:
                post(ours,0x10,0,0)
            try:
                app.wait(timeout=8)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
                raise
            assert app.returncode==0 and not exists(ours)
            print("OK · test process shutdown")

if __name__=="__main__":
    check(Path(next((i for i in sys.argv[1:] if not i.startswith("--")),"target/release/prisme.exe")))

