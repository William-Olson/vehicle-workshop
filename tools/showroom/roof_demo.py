"""Exercise the converted C8 with RAGE's built-in convertible controller."""
import json
import time


def capture(dest, pose_vehicle, frame, run):
    pose_vehicle((-119, 11.35, 1.62, 17.5))
    run("roof-driver")
    time.sleep(2)
    samples = []
    start = time.monotonic()

    def observe():
        result = run("roof-state")
        samples.append(dict(result, seconds=round(time.monotonic() - start, 3)))
        return result["state"], result["hinge"]

    def photo(name):
        run("sweep")
        frame().save(dest / f"{name}.png", compress_level=2)

    def move(command, moving, goal, target, name):
        print(f"Testing native {command}", flush=True)
        run(f"roof-{command}")
        end = time.monotonic() + 40
        captured = False
        while time.monotonic() < end:
            state, hinge = observe()
            if state == moving and not captured and -0.65 < hinge < -0.20:
                photo(name)
                captured = True
            if state == goal and abs(hinge - target) < .015 and captured:
                return
            time.sleep(.12)
        raise RuntimeError(f"Roof failed to {command} fully. See roof.json for the state and hinge positions.")

    try:
        state, hinge = observe()
        if state != 0 or abs(hinge - .1357) > .015:
            raise RuntimeError("Expected the closed C8 hardtop")
        photo("01-closed")
        move("lower", 1, 2, -.8911, "02-lowering")
        photo("03-open")
        move("raise", 3, 0, hinge, "04-raising")
        photo("05-closed")
    finally:
        (dest / "roof.json").write_text(json.dumps(samples, indent=2), encoding="utf-8")
