"""Verify converted pop-up headlights and the installed VISE light controller."""
import json
import time

MODEL = "204sjdmsportscar_gta5"
TRAVEL = {MODEL: .091, "70zr1_gta5": .148}


def door(package):
    manifest = package / "rvr-package.ini"
    return manifest.is_file() and "popup_headlights = door_dside_r" in (
        manifest.read_text(encoding="utf-8").partition("[files]")[0].splitlines())


def enabled(package, model=None):
    if door(package):
        return True
    manifest = package / "rvr-package.ini"
    if not manifest.is_file():
        return False
    header = manifest.read_text(encoding="utf-8").partition("[files]")[0].splitlines()
    return ("popup_headlights = true" in header and ("roof = fixed" in header or "roof = open" in header)
            and (package / "addon" / f"va_{model or package.name}.zcd").is_file())


def capture(dest, pose_vehicle, frame, run, *, model=MODEL):
    travel = TRAVEL.get(model)
    pose_vehicle((-27, 9.7, .94, 18.5) if model == MODEL else (-25, 10.1, 1.12, 18.5))
    run("popup-driver")
    time.sleep(9)  # Let the vehicle name overlay fade after seating the driver.
    samples = []
    start = time.monotonic()

    def photo(name):
        run("sweep")
        # The driver's radar occupies the bottom of the normal 1920x960 shot.
        frame().crop((0, 0, 1920, 800)).save(dest / f"{name}.png", compress_level=2)

    def observe():
        result = run("popup-state")
        samples.append(dict(result, seconds=round(time.monotonic() - start, 3)))
        return result

    try:
        closed = observe()
        if closed["state"] != 0:
            raise RuntimeError("Expected retracted lamps at startup")
        photo("01-off")
        for command, goal, name in (("illuminate", 2, "03-on"), ("dim", 0, "05-off")):
            run(command)
            end = time.monotonic() + 15
            moving = False
            while time.monotonic() < end:
                current = observe()
                rise = [current[side] - closed[side] for side in ("left", "right")]
                if travel is None:
                    intermediate = current["state"] == 1 and min(rise) > .01
                    if current["state"] == 2 and min(rise) > .025 and abs(rise[0] - rise[1]) < .01:
                        travel = sum(rise) / 2
                else:
                    intermediate = all(.2 * travel < d < .8 * travel for d in rise)
                if not moving and intermediate:
                    photo("02-raising" if goal else "04-retracting")
                    moving = True
                if moving and travel is not None and current["state"] == goal and all(abs(d - (travel if goal else 0)) < .005 for d in rise):
                    time.sleep(.35)
                    photo(name)
                    if goal and current.get("paired"):
                        # The inner pair has separate high-beam reflectors.
                        run("popup-high")
                        time.sleep(.6)
                        photo("03b-high")
                    break
                time.sleep(.06)
            else:
                raise RuntimeError(f"Both lamps failed to reach {name}. See popup.json")
    finally:
        (dest / "popup.json").write_text(json.dumps(samples, indent=2), encoding="utf-8")
