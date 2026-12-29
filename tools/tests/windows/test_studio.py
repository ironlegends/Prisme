"""Win32 scenario with outputs off. The subprocess writes to a temporary folder.

Run on an unlocked Windows desktop. No pixels are recorded.
Exercise native buttons and canvas drags and inspect the files Prisme saves.
This script never clicks Sync.
"""
import ctypes as ct
import json
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

from test_ui import (
    PTR,
    c_int,
    c_ssize_t,
    c_uint,
    child,
    define,
    find,
    send,
    show,
    u,
    visible,
    wait_for,
)

post = define(u, "PostMessageW", c_int, PTR, c_uint, ct.c_size_t, c_ssize_t)
owner = define(u, "GetWindowThreadProcessId", c_uint, PTR, PTR)
exists = define(u, "IsWindow", c_int, PTR)


def process(hwnd):
    pid = c_uint()
    owner(hwnd, ct.byref(pid))
    return pid.value


def press(h, *ids):
    for n in ids:
        assert n not in (17, 98, 100, 103), "Hardware commands are forbidden in the lab."
        ctl = wait_for(lambda n=n: child(h, n))
        wait_for(lambda ctl=ctl: visible(ctl))
        assert process(ctl) == process(h)
        assert post(ctl, 0xF5, 0, 0)
        time.sleep(.08)
        assert exists(h)


def refuse(h, control, title):
    press(h, control)
    dlg = wait_for(lambda: find("#32770", title))
    assert process(dlg) == process(h)
    no = wait_for(lambda: child(dlg, 7))
    assert process(no) == process(h) and post(no, 0xF5, 0, 0)
    wait_for(lambda: not exists(dlg))


def status_dialog(h):
    press(h, 18)
    def owned_dialog():
        for label in ("Devices and settings", "Appareils et réglages"):
            dialog = find("#32770", "Prisme · " + label)
            if dialog and process(dialog) == process(h):
                return dialog
        return None

    dlg = wait_for(owned_dialog)
    assert process(dlg) == process(h)
    lines = []

    @ct.WINFUNCTYPE(c_int, PTR, c_ssize_t)
    def read(ctl, _):
        buf = ct.create_unicode_buffer(4096)
        send(ctl, 13, len(buf), ct.addressof(buf))
        lines.append(buf.value)
        return 1
    u.EnumChildWindows(PTR(dlg), read, 0)
    post(dlg, 0x10, 0, 0)
    wait_for(lambda: not exists(dlg))
    return "\n".join(lines)


def details(h):
    status = status_dialog(h)
    assert not any(marker in status for marker in (
        "émission active", "—  actif", "sending data", "—  active",
    )), status
    return status


def no_frames(h):
    lines = details(h).splitlines()
    # GPU, RAM and OpenRGB counters appear only after an output has sent data.
    return (
        any(line.startswith("Govee · 0 trames · ") for line in lines)
        and "USB · mises à jour par contrôleur [0, 0, 0, 0, 0]" in lines
        and not any(" · trames [" in line or line.startswith("OpenRGB Direct · ") for line in lines)
    )


def read(path):
    return json.loads(wait_for(lambda: path.read_text("utf-8") if path.exists() else ""))


def scenario(program, root):
    from studio_windows import (
        button,
        choose,
        click,
        enabled,
        isolated,
        key,
        number,
        resize,
        title,
        tool,
        write,
    )
    from studio_windows import drag as move
    with isolated(program,root,strip=True) as (h,folder):
        library=folder/"collections.json"
        rules=folder/"macros.json"
        resize(h,1344,836)
        for page, control in ((21,1001),(20,405),(22,440),(23,81),(24,99),
                              (25,104),(26,205),(29,206),(176,580)):
            click(h,page)
            button(h,control)
        for name, control in (("Rendu",300),("Calques",480),("Peinture LED",453)):
            tool(h,name)
            button(h,control)
        click(h,20)
        button(h,405)
        print("OK · studio navigation",flush=True)
        click(h,426)
        click(h,801)
        number(h,803,73)
        click(h,809)
        assert "Ambiance écran" in title(button(h,405))
        click(h,21)
        refuse(h,1012,"Prisme · Source locale")
        click(h,1001)
        for _ in range(12):
            if (tile:=child(h,1042)) and visible(tile):
                break
            click(h,173)
            time.sleep(.15)
        click(h,1042)
        time.sleep(.45)
        assert "Double hélice" in details(h)
        print("OK · motion, audio rejection and scene pages",flush=True)
        click(h,20)
        click(h,22)
        click(h,933)
        number(h,445,5)
        click(h,933)
        click(h,449)
        assert "Activé" in title(button(h,450))
        click(h,450)
        assert "Désactivé" in title(button(h,450))
        click(h,450)
        assert "Activé" in title(button(h,450))
        if "--profil-pc" in sys.argv:
            # Center the selection before dragging regardless of the imported position.
            number(h,930,160)
            number(h,931,100)
            assert title(button(h,930)) == "X · 160"
            move(h,(622,307),(680,338))
            assert title(button(h,930)) != "X · 160"
            width = int(title(button(h,443)).split(" · ")[-1])
            target = width+1 if width < 640 else width-1
            number(h,443,target)
            assert title(button(h,443)).endswith(f" · {target}")
            number(h,442,33)
            assert "33°" in title(button(h,442))
            key(h,39)
            choose(h,440,query="Govee")
            click(h,464)
            key(h,39)
            key(h,40)
        choose(h,440,query="BlackWidow")
        click(h,423)
        click(h,455)
        click(h,454)
        number(h,461,2)
        click(h,462)
        choose(h,460,2)
        click(h,458)
        tool(h,"Calques")
        click(h,480)
        choose(h,482,query="Lotus")
        choose(h,483,1)
        number(h,484,37)
        number(h,486,122)
        move(h,(312,143),(802,358))
        click(h,492)
        click(h,491)
        click(h,493)
        click(h,401)
        button(h,501)
        click(h,402)
        assert not visible(child(h,501))
        click(h,23)
        click(h,80)
        # A saved layout cannot authorize a lamp in the read-only lab.
        assert not enabled(button(h,474)) and not enabled(button(h,475))
        click(h,473)
        click(h,24)
        if "--profil-pc" in sys.argv:
            wait_for(lambda:visible(child(h,548)))
            click(h,548)
            wait_for(lambda:visible(child(h,541)))
            if enabled(button(h,95)):
                click(h,95)
                assert enabled(button(h,98))
                click(h,94)
                assert not enabled(button(h,98))
            choose(h,541,1)
            choose(h,541,0)
        print("OK · placement, painting, masks, outputs and cooling without applying changes", flush=True)
        click(h,25)
        refuse(h,104,"Prisme · Historique")
        click(h,348)
        click(h,343)
        choose(h,540,query="Fréquence GPU")
        assert "Fréquence GPU" in title(button(h,540))
        choose(h,540,query="Ventilateurs")
        choose(h,547,1)
        click(h,347)
        move(h,(355,144),(624,144))
        wait_for(lambda:enabled(button(h,349)))
        click(h,349)
        click(h,348)
        data=wait_for(lambda:next(folder.glob("capteurs-*.csv"),None))
        values=wait_for(lambda:data.read_text().splitlines() if data.stat().st_size else None)
        assert len(values)>=2 and all(len(row.split(","))==15 for row in values)
        assert values[0].endswith("cpu_temp_c,cpu_fan_rpm,case_fan_max_rpm,pump_rpm")
        assert all(v.isdigit() or not v for row in values[1:] for v in row.split(","))
        print("OK · cards, sizes, NVIDIA sensors, continuous monitoring and CSV export",flush=True)
        tool(h,"Rendu")
        click(h,300)
        time.sleep(.7)
        move(h,(310,155),(757,480))
        click(h,300)
        click(h,301)
        click(h,302)
        number(h,306,107)
        number(h,308,111)
        number(h,312,"1,24")
        choose(h,316,query="Plasma")
        choose(h,320,1)
        click(h,403)
        write(h,206,"Essai cinéma")
        click(h,153)
        saved=read(library)["slots"][0]
        assert saved["name"]=="Essai cinéma"
        look=saved["look"]
        assert "timeline" not in look
        assert look["motion"]["mode"]=="halo" and look["motion"]["sensitivity"]==73
        assert not set(look)&{"face","dial","theme"}
        assert look["grade"]["bars"] and look["grade"]["mirror"]
        assert look["grade"]["gamma"]==124 and look["grade"]["contrast"]==107
        assert 55<look["grade"]["crop"][2]<75,look["grade"]["crop"]
        assert look["overlay"]=="Plasma" and look["blend_mode"]==1
        assert look["calibration"]["keyboard"]["hue"]==5
        paint=look["paint"]["zones"]["keyboard"]
        assert paint["reversed"] and paint["order"]==2 and len(paint["pixels"])==111
        assert "1" not in paint["pixels"]
        assert len(look["layers"])==1
        layer=look["layers"][0]
        assert (layer["art"],layer["opacity"],layer["angle"],layer["blend_mode"])==("Lotus",37,122,1)
        assert layer["mask"]!=[0,0,100,100]
        dashboard=look["dashboard"]
        assert dashboard["items"]==["Ram","Fans","Gpu","Temperature"],dashboard
        assert dashboard["sizes"]==[4,5,4,4] and dashboard["window"]==3
        assert dashboard["styles"][1]=="Bars"
        if "--profil-pc" in sys.argv:
            assert "keyboard" in look["places"] and "1" in look["areas"]
        assert not set(look)&{"wake","usb","sdk","consent","mode"}
        print("OK · saved settings, LCD and cropping verified",flush=True)
        click(h,167)
        click(h,168)
        exported=wait_for(lambda:next(folder.glob("*.prisme.json"),None))
        assert read(exported)==saved
        # Export and save use separate Win32 messages.
        # The first file can appear before the second save completes.
        wait_for(lambda:read(library).get("startup") is not None)
        assert read(library)["startup"]==look
        for n in (151,20,58,29):
            click(h,n)
        write(h,206,"Écran")
        for n in (153,150,152):
            click(h,n)
        wait_for(lambda:len(read(library)["slots"])==6)
        assert read(library)["slots"][3]["look"]["scene"]=="Screen"
        refuse(h,154,"Prisme · Profils")
        assert read(library)["slots"][0]==saved
        click(h,164)
        click(h,163)
        time.sleep(1)
        click(h,163)
        click(h,26)
        write(h,205,"prisme-fixture.exe")
        click(h,114)
        assert read(rules)[0]["rules"][0]["action"]=="Next"
        click(h,118)
        wait_for(lambda: not enabled(button(h, 115)))
        click(h,118)
        wait_for(lambda: enabled(button(h, 115)))
        click(h,115)
        time.sleep(.81)
        click(h,115)
        click(h,563)
        choose(h,561,query="Scène précédente")
        click(h,114)
        wait_for(lambda:len(read(rules))==2)
        assert read(rules)[1]["rules"][0]["action"]=="Previous"
        refuse(h,120,"Prisme · Macros")
        assert len(read(rules)[1]["rules"])==1
        click(h,16)
        wait_for(lambda:"Reprendre" in title(button(h,16)))
        click(h,16)
        wait_for(lambda:"Pause" in title(button(h,16)))
        assert no_frames(h)
        show(h,6)
        wait_for(lambda:not visible(h))
        send(h,0x8004,1,0x202)
        wait_for(lambda:visible(h))
        print("OK · export, shuffle, two macro layers, pause and tray", flush=True)
    with isolated(program,root,strip=True) as (h,folder):
        assert "Piste vidéo" not in details(h)
        click(h,29)
        click(h,168)
        wait_for(lambda:read(library)["startup"] is None)
        print("OK · reopened saved preview with outputs off",flush=True)
    assert not find("PrismeLabIsolated",None)


if __name__ == "__main__":
    assert sys.platform == "win32"
    executable = Path(next((s for s in sys.argv[1:] if not s.startswith("--")),
                           "target/debug/prisme.exe")).resolve(strict=True)
    with TemporaryDirectory(prefix="prisme-test-") as tmp:
        scenario(executable, Path(tmp))
