#!/usr/bin/env python3
"""Idle resource and capture latency measurements for Intend (Linux only).

Idle CPU comes from /proc/<pid>/stat (utime + stime) and memory from
/proc/<pid>/smaps_rollup (Pss and Private_Clean + Private_Dirty), summed over
the whole process tree rooted at the Intend process, including WebKit
children. No third-party modules are used.
"""

import argparse
import ctypes
import os
import platform
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from datetime import date, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MARKER_RE = re.compile(r"INTEND_CAPTURE_READY\s+(\d+)")
CLK_TCK = os.sysconf(os.sysconf_names["SC_CLK_TCK"])


def app_data_dir(xdg_data_home: Path) -> Path:
    return xdg_data_home / "app.intend.desktop"


def seed_data(xdg_data_home: Path, scenario: str) -> None:
    data_dir = app_data_dir(xdg_data_home)
    data_dir.mkdir(parents=True, exist_ok=True)
    db_path = data_dir / "intend.sqlite3"
    if db_path.exists():
        db_path.unlink()
    schema = (ROOT / "docs" / "schema.sql").read_text()
    conn = sqlite3.connect(db_path)
    try:
        conn.executescript(schema)
        today = datetime.now().strftime("%Y-%m-%d")
        now_ms = int(time.time() * 1000)
        if scenario == "strip":
            conn.execute(
                "INSERT INTO days(local_day, intention, updated_ms) VALUES (?, ?, ?)",
                (today, "Measure idle resources", now_ms),
            )
        elif scenario == "strip-hover":
            conn.execute(
                "INSERT INTO days(local_day, intention, updated_ms) VALUES (?, ?, ?)",
                (
                    today,
                    "Measure idle resources with a sentence long enough to overflow the companion strip",
                    now_ms,
                ),
            )
        elif scenario == "day-closed":
            conn.execute(
                "INSERT INTO days(local_day, intention, closed_ms, updated_ms) VALUES (?, ?, ?, ?)",
                (today, "Measure idle resources", now_ms, now_ms),
            )
        else:
            raise SystemExit(f"unknown scenario: {scenario}")
        conn.commit()
    finally:
        conn.close()


def read_stat(pid: int):
    try:
        text = Path(f"/proc/{pid}/stat").read_text()
    except OSError:
        return None
    close = text.rfind(")")
    if close < 0:
        return None
    parts = text[close + 2 :].split()
    if len(parts) < 13:
        return None
    try:
        ppid = int(parts[1])
        utime = int(parts[11])
        stime = int(parts[12])
    except ValueError:
        return None
    return ppid, utime + stime


def process_tree(root: int):
    procs = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        info = read_stat(pid)
        if info is not None:
            procs[pid] = info
    children = {}
    for pid, (ppid, _ticks) in procs.items():
        children.setdefault(ppid, []).append(pid)
    tree = []
    stack = [root]
    seen = set()
    while stack:
        pid = stack.pop()
        if pid in seen or pid not in procs:
            continue
        seen.add(pid)
        tree.append(pid)
        stack.extend(children.get(pid, []))
    return tree, procs


def tree_pids(root: int):
    return set(process_tree(root)[0])


def read_memory(pid: int):
    try:
        lines = Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
    except OSError:
        return None
    values = {"pss": 0, "private_clean": 0, "private_dirty": 0, "rss": 0}
    keys = {
        "Pss:": "pss",
        "Private_Clean:": "private_clean",
        "Private_Dirty:": "private_dirty",
        "Rss:": "rss",
    }
    for line in lines:
        for label, key in keys.items():
            if line.startswith(label):
                match = re.search(r"(\d+)\s+kB", line)
                if match:
                    values[key] += int(match.group(1))
                break
    return values


def read_name(pid: int) -> str:
    try:
        return Path(f"/proc/{pid}/comm").read_text().strip()
    except OSError:
        return "?"


def sample_tree(root: int, duration: float):
    tree, procs = process_tree(root)
    if root not in tree:
        raise RuntimeError(f"Intend process {root} is not running")
    last_ticks = {pid: procs[pid][1] for pid in tree}
    total_ticks = 0
    started = time.monotonic()
    while True:
        elapsed = time.monotonic() - started
        remaining = duration - elapsed
        if remaining <= 0:
            break
        time.sleep(min(0.5, remaining))
        tree, procs = process_tree(root)
        for pid in tree:
            ticks = procs[pid][1]
            previous = last_ticks.get(pid, 0)
            if ticks >= previous:
                total_ticks += ticks - previous
            last_ticks[pid] = ticks
    elapsed = time.monotonic() - started
    tree, procs = process_tree(root)
    pss = private_clean = private_dirty = rss = 0
    processes = []
    for pid in tree:
        mem = read_memory(pid)
        if mem is None:
            continue
        pss += mem["pss"]
        private_clean += mem["private_clean"]
        private_dirty += mem["private_dirty"]
        rss += mem["rss"]
        processes.append(
            {
                "pid": pid,
                "name": read_name(pid),
                "pss_kb": mem["pss"],
                "private_kb": mem["private_clean"] + mem["private_dirty"],
            }
        )
    cpu_seconds = total_ticks / CLK_TCK
    return {
        "elapsed_s": round(elapsed, 3),
        "cpu_seconds": round(cpu_seconds, 3),
        "cpu_percent": (cpu_seconds / elapsed * 100.0) if elapsed > 0 else 0.0,
        "pss_kb": pss,
        "private_kb": private_clean + private_dirty,
        "rss_kb": rss,
        "processes": processes,
    }


def make_env(workdir: Path, dbus_address: str | None):
    data_home = workdir / "data"
    config_home = workdir / "config"
    cache_home = workdir / "cache"
    for path in (data_home, config_home, cache_home):
        path.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["XDG_DATA_HOME"] = str(data_home)
    env["XDG_CONFIG_HOME"] = str(config_home)
    env["XDG_CACHE_HOME"] = str(cache_home)
    if dbus_address:
        env["DBUS_SESSION_BUS_ADDRESS"] = dbus_address
    return env


def start_private_dbus():
    if shutil.which("dbus-daemon") is None:
        return None
    try:
        output = subprocess.check_output(
            ["dbus-daemon", "--session", "--fork", "--print-address=1", "--print-pid=1"],
            text=True,
            timeout=5,
        )
    except Exception:
        return None
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    if len(lines) < 2:
        return None
    return {"address": lines[0], "pid": int(lines[1])}


class X11Windows:
    def __init__(self, display_name: str | None = None):
        self.x11 = ctypes.CDLL("libX11.so.6")
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        self.x11.XQueryTree.restype = ctypes.c_int
        self.x11.XQueryTree.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
            ctypes.POINTER(ctypes.c_uint),
        ]
        self.x11.XFree.argtypes = [ctypes.c_void_p]
        self.x11.XFetchName.restype = ctypes.c_int
        self.x11.XFetchName.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_char_p),
        ]
        self.x11.XGetWindowProperty.restype = ctypes.c_int
        self.x11.XGetWindowProperty.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_long,
            ctypes.c_long,
            ctypes.c_int,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_void_p),
        ]
        self.x11.XInternAtom.restype = ctypes.c_ulong
        self.x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        self.x11.XSendEvent.restype = ctypes.c_int
        self.x11.XSendEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_long,
            ctypes.c_void_p,
        ]
        self.x11.XFlush.argtypes = [ctypes.c_void_p]
        self.x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        self.x11.XTranslateCoordinates.restype = ctypes.c_int
        self.x11.XTranslateCoordinates.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_ulong),
        ]
        self.x11.XWarpPointer.restype = ctypes.c_int
        self.x11.XWarpPointer.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_uint,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_int,
        ]
        self.x11.XQueryPointer.restype = ctypes.c_int
        self.x11.XQueryPointer.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_uint),
        ]
        self.display = self.x11.XOpenDisplay(
            display_name.encode() if display_name else None
        )
        if not self.display:
            raise RuntimeError("cannot open X display")

    def close(self):
        if self.display:
            self.x11.XCloseDisplay(self.display)
            self.display = None

    def __enter__(self):
        return self

    def __exit__(self, *_args):
        self.close()

    def _children(self, window: int):
        root = ctypes.c_ulong()
        parent = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        ok = self.x11.XQueryTree(
            self.display,
            window,
            ctypes.byref(root),
            ctypes.byref(parent),
            ctypes.byref(children),
            ctypes.byref(count),
        )
        if not ok:
            return []
        result = [children[i] for i in range(count.value)]
        if children:
            self.x11.XFree(children)
        return result

    def _name(self, window: int):
        name = ctypes.c_char_p()
        if not self.x11.XFetchName(self.display, window, ctypes.byref(name)):
            return ""
        if not name.value:
            return ""
        text = name.value.decode("utf-8", "replace")
        self.x11.XFree(name)
        return text

    def _pid(self, window: int):
        atom = self.x11.XInternAtom(self.display, b"_NET_WM_PID", 0)
        actual_type = ctypes.c_ulong()
        actual_format = ctypes.c_int()
        nitems = ctypes.c_ulong()
        bytes_after = ctypes.c_ulong()
        prop = ctypes.c_void_p()
        status = self.x11.XGetWindowProperty(
            self.display,
            window,
            atom,
            0,
            1,
            0,
            6,  # XA_CARDINAL
            ctypes.byref(actual_type),
            ctypes.byref(actual_format),
            ctypes.byref(nitems),
            ctypes.byref(bytes_after),
            ctypes.byref(prop),
        )
        if status != 0 or not prop.value or nitems.value < 1 or actual_format.value != 32:
            if prop.value:
                self.x11.XFree(prop)
            return None
        try:
            return int(ctypes.cast(prop, ctypes.POINTER(ctypes.c_ulong))[0])
        finally:
            self.x11.XFree(prop)

    def _geometry(self, window: int):
        class XWindowAttributes(ctypes.Structure):
            _fields_ = [
                ("x", ctypes.c_int),
                ("y", ctypes.c_int),
                ("width", ctypes.c_int),
                ("height", ctypes.c_int),
                ("border_width", ctypes.c_int),
                ("depth", ctypes.c_int),
                ("visual", ctypes.c_void_p),
                ("root", ctypes.c_ulong),
                ("class", ctypes.c_int),
                ("bit_gravity", ctypes.c_int),
                ("win_gravity", ctypes.c_int),
                ("backing_store", ctypes.c_int),
                ("backing_planes", ctypes.c_ulong),
                ("backing_pixel", ctypes.c_ulong),
                ("save_under", ctypes.c_int),
                ("colormap", ctypes.c_ulong),
                ("map_installed", ctypes.c_int),
                ("map_state", ctypes.c_int),
                ("all_event_masks", ctypes.c_long),
                ("your_event_mask", ctypes.c_long),
                ("do_not_propagate_mask", ctypes.c_long),
                ("override_redirect", ctypes.c_int),
                ("screen", ctypes.c_void_p),
            ]

        attrs = XWindowAttributes()
        self.x11.XGetWindowAttributes.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(XWindowAttributes),
        ]
        self.x11.XGetWindowAttributes.restype = ctypes.c_int
        if not self.x11.XGetWindowAttributes(
            self.display, window, ctypes.byref(attrs)
        ):
            return None
        return attrs.width, attrs.height, attrs.map_state

    def screen_center(self, window: int):
        geometry = self._geometry(window)
        if geometry is None:
            return None
        width, height, map_state = geometry
        if map_state != 2:
            return None
        root = self.x11.XDefaultRootWindow(self.display)
        dest_x = ctypes.c_int()
        dest_y = ctypes.c_int()
        child = ctypes.c_ulong()
        ok = self.x11.XTranslateCoordinates(
            self.display,
            window,
            root,
            width // 2,
            height // 2,
            ctypes.byref(dest_x),
            ctypes.byref(dest_y),
            ctypes.byref(child),
        )
        if not ok:
            return None
        return dest_x.value, dest_y.value

    def find_strip(self, pids=None):
        root = self.x11.XDefaultRootWindow(self.display)
        for window in self._children(root):
            if self._name(window) != "Intend":
                continue
            if pids is not None and self._pid(window) not in pids:
                continue
            geometry = self._geometry(window)
            if geometry is None:
                continue
            width, height, map_state = geometry
            if map_state != 2:
                continue
            if width < 600 and height < 200:
                return window
        return None

    def hover_strip(self, pids=None):
        window = self.find_strip(pids)
        if window is None:
            return False
        center = self.screen_center(window)
        if center is None:
            return False
        x, y = center
        xdotool = shutil.which("xdotool")
        if xdotool:
            moved = subprocess.run(
                [xdotool, "mousemove", "--sync", str(x), str(y)],
                check=False,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            if moved.returncode == 0 and self.pointer_over_window(window):
                return True
        root = self.x11.XDefaultRootWindow(self.display)
        self.x11.XWarpPointer(self.display, 0, root, 0, 0, 0, 0, x, y)
        self.x11.XFlush(self.display)
        return self.pointer_over_window(window)

    def screen_origin(self, window: int):
        root = self.x11.XDefaultRootWindow(self.display)
        dest_x = ctypes.c_int()
        dest_y = ctypes.c_int()
        child = ctypes.c_ulong()
        ok = self.x11.XTranslateCoordinates(
            self.display,
            window,
            root,
            0,
            0,
            ctypes.byref(dest_x),
            ctypes.byref(dest_y),
            ctypes.byref(child),
        )
        if not ok:
            return None
        return dest_x.value, dest_y.value

    def pointer_root_position(self):
        root = self.x11.XDefaultRootWindow(self.display)
        root_return = ctypes.c_ulong()
        child_return = ctypes.c_ulong()
        root_x = ctypes.c_int()
        root_y = ctypes.c_int()
        win_x = ctypes.c_int()
        win_y = ctypes.c_int()
        mask = ctypes.c_uint()
        ok = self.x11.XQueryPointer(
            self.display,
            root,
            ctypes.byref(root_return),
            ctypes.byref(child_return),
            ctypes.byref(root_x),
            ctypes.byref(root_y),
            ctypes.byref(win_x),
            ctypes.byref(win_y),
            ctypes.byref(mask),
        )
        if not ok:
            return None
        return root_x.value, root_y.value

    def pointer_over_window(self, window: int):
        geometry = self._geometry(window)
        origin = self.screen_origin(window)
        pointer = self.pointer_root_position()
        if geometry is None or origin is None or pointer is None:
            return False
        width, height, map_state = geometry
        if map_state != 2:
            return False
        left, top = origin
        px, py = pointer
        return left <= px < left + width and top <= py < top + height

    def send_delete(self, window: int):
        class XClientMessageEvent(ctypes.Structure):
            _fields_ = [
                ("type", ctypes.c_int),
                ("serial", ctypes.c_ulong),
                ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong),
                ("message_type", ctypes.c_ulong),
                ("format", ctypes.c_int),
                ("data", ctypes.c_long * 5),
            ]

        protocols = self.x11.XInternAtom(self.display, b"WM_PROTOCOLS", 0)
        delete = self.x11.XInternAtom(self.display, b"WM_DELETE_WINDOW", 0)
        buffer = (ctypes.c_long * 24)()
        event = ctypes.cast(buffer, ctypes.POINTER(XClientMessageEvent)).contents
        event.type = 33
        event.serial = 0
        event.send_event = 1
        event.display = self.display
        event.window = window
        event.message_type = protocols
        event.format = 32
        event.data[0] = delete
        event.data[1] = 0
        self.x11.XSendEvent(
            self.display, window, 0, 0, ctypes.cast(buffer, ctypes.c_void_p)
        )
        self.x11.XFlush(self.display)

    def close_titled(
        self, title="Intend", min_width=None, max_width=None, all_windows=False, pids=None
    ):
        root = self.x11.XDefaultRootWindow(self.display)
        closed = 0
        for window in self._children(root):
            if self._name(window) != title:
                continue
            if pids is not None and self._pid(window) not in pids:
                continue
            geometry = self._geometry(window)
            if geometry is None:
                continue
            width, _height, map_state = geometry
            if map_state != 2:  # IsViewable
                continue
            if not all_windows:
                if min_width is not None and width < min_width:
                    continue
                if max_width is not None and width > max_width:
                    continue
            self.send_delete(window)
            closed += 1
        return closed


def stop_process(proc):
    if proc.poll() is not None:
        return
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except OSError:
        pass
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except OSError:
            pass
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            pass


def tail_log(path: Path, lines=20):
    try:
        content = path.read_text(errors="replace").splitlines()
    except OSError:
        return ""
    return "\n".join(content[-lines:])


def measure_scenario(binary: Path, scenario: str, warmup: float, duration: float, x11: X11Windows | None, dbus_address):
    workdir = Path(tempfile.mkdtemp(prefix=f"intend-measure-{scenario}-"))
    env = make_env(workdir, dbus_address)
    seed_data(Path(env["XDG_DATA_HOME"]), scenario)
    log_path = workdir / "app.log"
    with open(log_path, "wb") as log:
        proc = subprocess.Popen(
            [str(binary)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
    try:
        deadline = time.monotonic() + 15
        time.sleep(1.5)
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(
                    f"Intend exited during startup:\n{tail_log(log_path)}"
                )
            if not x11:
                break
            if scenario in ("strip", "strip-hover"):
                # Close the day window; the companion strip stays visible.
                if x11.close_titled(
                    "Intend", min_width=600, pids=tree_pids(proc.pid)
                ):
                    break
            else:
                # Closing the day hides the strip; close the remaining day window too.
                closed = x11.close_titled("Intend", pids=tree_pids(proc.pid))
                if closed:
                    time.sleep(0.3)
                    x11.close_titled("Intend", pids=tree_pids(proc.pid))
                    break
            time.sleep(0.2)
        time.sleep(warmup)
        if proc.poll() is not None:
            raise RuntimeError(f"Intend exited during warm-up:\n{tail_log(log_path)}")
        if scenario == "strip-hover":
            if not x11:
                raise RuntimeError("strip-hover needs an X11 display")
            if not x11.hover_strip(tree_pids(proc.pid)):
                raise RuntimeError("could not park the pointer on the companion strip")
            # Two 9 s marquee runs must finish before the idle sample starts.
            time.sleep(19)
            strip = x11.find_strip(tree_pids(proc.pid))
            if strip is None or not x11.pointer_over_window(strip):
                raise RuntimeError("pointer left the companion strip before sampling")
        result = sample_tree(proc.pid, duration)
        result["scenario"] = scenario
        return result
    finally:
        stop_process(proc)


def wait_for_marker(log_path: Path, offset: int, t0_ms: float, timeout: float):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            with open(log_path, "rb") as handle:
                handle.seek(offset)
                chunk = handle.read()
        except OSError:
            chunk = b""
        text = chunk.decode("utf-8", "replace")
        for match in MARKER_RE.finditer(text):
            stamp = int(match.group(1))
            if stamp >= t0_ms - 20:
                return stamp
        time.sleep(0.002)
    return None


def percentile(values, fraction):
    if not values:
        return None
    ordered = sorted(values)
    index = max(0, min(len(ordered) - 1, int(-(-len(ordered) * fraction // 1)) - 1))
    return ordered[index]


def summarize_latency(values, failures):
    return {
        "attempts": len(values) + failures,
        "succeeded": len(values),
        "failures": failures,
        "min": min(values) if values else None,
        "p50": percentile(values, 0.50),
        "p95": percentile(values, 0.95),
        "max": max(values) if values else None,
        "values": values,
    }


def measure_warm_latency(binary: Path, attempts: int, x11: X11Windows | None, dbus_address):
    workdir = Path(tempfile.mkdtemp(prefix="intend-measure-latency-"))
    env = make_env(workdir, dbus_address)
    seed_data(Path(env["XDG_DATA_HOME"]), "strip")
    log_path = workdir / "app.log"
    with open(log_path, "wb") as log:
        proc = subprocess.Popen(
            [str(binary)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
    values = []
    failures = 0
    try:
        if x11:
            deadline = time.monotonic() + 10
            first = True
            while time.monotonic() < deadline:
                if proc.poll() is not None:
                    raise RuntimeError(
                        f"Intend exited before latency run:\n{tail_log(log_path)}"
                    )
                if x11.close_titled(
                    "Intend", min_width=600, pids=tree_pids(proc.pid)
                ):
                    break
                time.sleep(1.0 if first else 0.2)
                first = False
        else:
            time.sleep(2.0)
        time.sleep(0.5)
        if proc.poll() is not None:
            raise RuntimeError(f"Intend exited before latency run:\n{tail_log(log_path)}")
        for _ in range(attempts):
            offset = log_path.stat().st_size if log_path.exists() else 0
            t0_ms = time.time_ns() / 1_000_000.0
            second = subprocess.Popen(
                [str(binary), "--capture"],
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            stamp = wait_for_marker(log_path, offset, t0_ms, timeout=5.0)
            try:
                second.wait(timeout=3)
            except subprocess.TimeoutExpired:
                second.kill()
                second.wait()
            if stamp is None:
                failures += 1
            else:
                values.append(stamp - t0_ms)
            if x11:
                # Dismiss/hide the capture window so the next attempt exercises show and focus again.
                x11.close_titled(
                    "Intend", min_width=500, max_width=700, pids=tree_pids(proc.pid)
                )
            time.sleep(0.12)
        if failures and not values:
            raise RuntimeError(
                "no capture-ready marker seen; latency needs a debug build "
                f"(cfg(debug_assertions)). Log:\n{tail_log(log_path)}"
            )
        return summarize_latency(values, failures)
    finally:
        stop_process(proc)


def measure_cold_latency(binary: Path, attempts: int, dbus_address):
    values = []
    failures = 0
    for _ in range(attempts):
        workdir = Path(tempfile.mkdtemp(prefix="intend-measure-cold-"))
        env = make_env(workdir, dbus_address)
        seed_data(Path(env["XDG_DATA_HOME"]), "strip")
        log_path = workdir / "app.log"
        with open(log_path, "wb") as log:
            t0_ms = time.time_ns() / 1_000_000.0
            proc = subprocess.Popen(
                [str(binary), "--capture"],
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
        try:
            stamp = wait_for_marker(log_path, 0, t0_ms, timeout=8.0)
            if stamp is None:
                failures += 1
            else:
                values.append(stamp - t0_ms)
        finally:
            stop_process(proc)
        time.sleep(0.15)
    if failures and not values:
        raise RuntimeError(
            "no capture-ready marker seen on cold launch; latency needs a debug build"
        )
    return summarize_latency(values, failures)


def readable_build(path: Path) -> str:
    try:
        shown = path.resolve().relative_to(ROOT)
    except ValueError:
        shown = path
    profile = "release" if "release" in path.parts else "debug"
    return f"{profile} (`{shown}`)"


def cpu_name() -> str:
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "unknown CPU"


def os_name() -> str:
    try:
        for line in Path("/etc/os-release").read_text().splitlines():
            if line.startswith("PRETTY_NAME="):
                return line.split("=", 1)[1].strip().strip('"')
    except OSError:
        pass
    return platform.platform()


def format_memory(kb: int) -> str:
    return f"{kb / 1024.0:.1f}"


def write_markdown(
    out_path: Path,
    idle_results,
    warm_latency,
    cold_latency,
    warmup: float,
    duration: float,
    attempts: int,
    idle_binary: Path,
    latency_binary: Path,
    display_name: str | None,
):
    now_date = date.today().isoformat()
    scenario_labels = {
        "strip": "Strip only (day window closed)",
        "strip-hover": "Strip hovered (pointer parked on the strip)",
        "day-closed": "Day closed (tray only)",
    }
    short_run = warmup < 60 or duration < 300 or attempts < 30
    lines = [
        "# Measurements",
        "",
        f"- OS: {os_name()} ({platform.machine()})",
        f"- Kernel: {platform.release()}",
        f"- CPU: {cpu_name()}",
        f"- Date: {now_date}",
        f"- Tool: `/proc/<pid>/smaps_rollup` (Pss, Private_Clean + Private_Dirty) and `/proc/<pid>/stat` (utime + stime), summed over the Intend process tree including WebKit children.",
        f"- Idle run: {warmup:g} s warm-up, {duration:g} s sample; build {readable_build(idle_binary)}; display `{display_name or os.environ.get('DISPLAY', 'unset')}`.",
        f"- Capture latency: `intend --capture` to shown and focused capture window, debug-only stderr marker (no capture text), {attempts} attempts; latency build {readable_build(latency_binary)}.",
    ]
    if short_run:
        lines.append(
            "- Short run: shorter than the 60 s warm-up, 300 s sample and 30 attempts of a full measurement."
        )
    lines.extend(
        [
            "",
            "| State | Processes | Idle CPU (% of one core) | Pss (MiB) | Private Clean+Dirty (MiB) |",
            "| --- | ---: | ---: | ---: | ---: |",
        ]
    )
    for result in idle_results:
        names = ", ".join(sorted({p["name"] for p in result["processes"]}))
        lines.append(
            "| {} | {} ({}) | {:.2f} | {} | {} |".format(
                scenario_labels.get(result["scenario"], result["scenario"]),
                len(result["processes"]),
                names,
                result["cpu_percent"],
                format_memory(result["pss_kb"]),
                format_memory(result["private_kb"]),
            )
        )
    lines.extend(
        [
            "",
            "| Capture latency | Attempts | Failures | Min (ms) | p50 (ms) | p95 (ms) | Max (ms) |",
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
        ]
    )

    def add_latency(label, summary):
        if summary is None:
            return
        if summary["values"]:
            lines.append(
                "| {} | {} | {} | {:.1f} | {:.1f} | {:.1f} | {:.1f} |".format(
                    label,
                    summary["attempts"],
                    summary["failures"],
                    summary["min"],
                    summary["p50"],
                    summary["p95"],
                    summary["max"],
                )
            )
        else:
            lines.append(
                f"| {label} | {summary['attempts']} | {summary['failures']} | - | - | - | - |"
            )

    add_latency("Warm invocation (running app)", warm_latency)
    add_latency("Cold launch (`--capture` starts app)", cold_latency)
    lines.append("")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(lines))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--latency-binary", default=None)
    parser.add_argument("--warmup", type=float, default=None)
    parser.add_argument("--sample", type=float, default=None)
    parser.add_argument("--attempts", type=int, default=None)
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--scenarios", default="strip,strip-hover,day-closed")
    parser.add_argument("--out", default=str(ROOT / "docs" / "measurements.md"))
    parser.add_argument("--no-latency", action="store_true")
    parser.add_argument("--latency-mode", choices=["warm", "cold", "both", "none"], default="both")
    parser.add_argument("--display", default=os.environ.get("DISPLAY"))
    args = parser.parse_args()
    if args.quick:
        if args.warmup is None:
            args.warmup = 2.0
        if args.sample is None:
            args.sample = 5.0
        if args.attempts is None:
            args.attempts = 5
    else:
        if args.warmup is None:
            args.warmup = 60.0
        if args.sample is None:
            args.sample = 300.0
        if args.attempts is None:
            args.attempts = 30

    idle_binary = Path(args.binary).expanduser().resolve()
    if not idle_binary.is_file():
        raise SystemExit(f"binary not found: {idle_binary}")
    latency_binary = (
        Path(args.latency_binary).expanduser().resolve()
        if args.latency_binary
        else idle_binary
    )
    if not latency_binary.is_file():
        raise SystemExit(f"latency binary not found: {latency_binary}")
    scenarios = [s.strip() for s in args.scenarios.split(",") if s.strip()]
    for scenario in scenarios:
        if scenario not in ("strip", "strip-hover", "day-closed"):
            raise SystemExit(f"unknown scenario: {scenario}")

    if args.display:
        os.environ["DISPLAY"] = args.display
    dbus = start_private_dbus()
    dbus_address = dbus["address"] if dbus else None
    x11 = None
    if args.display:
        try:
            x11 = X11Windows(args.display)
        except Exception as error:
            print(f"warning: X11 helpers unavailable: {error}", file=sys.stderr)

    try:
        idle_results = []
        for scenario in scenarios:
            print(f"measuring {scenario}: warm-up {args.warmup:g}s, sample {args.sample:g}s", file=sys.stderr)
            idle_results.append(
                measure_scenario(
                    idle_binary, scenario, args.warmup, args.sample, x11, dbus_address
                )
            )
        warm_latency = None
        cold_latency = None
        if not args.no_latency and args.latency_mode != "none":
            print(f"measuring capture latency: {args.attempts} attempts", file=sys.stderr)
            if args.latency_mode in ("warm", "both"):
                warm_latency = measure_warm_latency(
                    latency_binary, args.attempts, x11, dbus_address
                )
            if args.latency_mode in ("cold", "both"):
                cold_latency = measure_cold_latency(
                    latency_binary, args.attempts, dbus_address
                )
        write_markdown(
            Path(args.out),
            idle_results,
            warm_latency,
            cold_latency,
            args.warmup,
            args.sample,
            args.attempts,
            idle_binary,
            latency_binary,
            args.display,
        )
        print(f"wrote {args.out}", file=sys.stderr)
    finally:
        if x11:
            x11.close()
        if dbus:
            try:
                os.kill(dbus["pid"], signal.SIGTERM)
            except OSError:
                pass


if __name__ == "__main__":
    main()
