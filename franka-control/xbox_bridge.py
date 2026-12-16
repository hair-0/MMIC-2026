"""Optional pygame comparison tool. Standard output contains JSON lines only."""
import argparse
import json
import os
import time

os.environ.setdefault("PYGAME_HIDE_SUPPORT_PROMPT", "1")
os.environ["SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS"] = "1"
AXES = ("lx", "ly", "rx", "ry", "lt", "rt")
BUTTONS = ("a", "b", "x", "y", "back", "guide", "start", "ls", "rs", "lb", "rb",
           "dpup", "dpdown", "dpleft", "dpright")


def emit(**data):
    print(json.dumps(data, separators=(",", ":")), flush=True)


def read_pad(controller):
    # Controller enums are SDL logical identifiers, independent of physical counts.
    result = {name: max(-1. if i < 4 else 0., min(1., controller.get_axis(i) / 32767.))
              for i, name in enumerate(AXES)}
    result.update({name: bool(controller.get_button(i)) for i, name in enumerate(BUTTONS)})
    return result


def devices(pygame, api):
    for index in range(pygame.joystick.get_count()):
        j = pygame.joystick.Joystick(index)
        yield dict(index=index, name=j.get_name(), guid=j.get_guid(), instance=j.get_instance_id(),
                   axes=j.get_numaxes(), buttons=j.get_numbuttons(), hats=j.get_numhats(),
                   mapped=bool(api.is_controller(index)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--list', action='store_true')
    parser.add_argument('--device', type=int)
    args = parser.parse_args()
    try:
        import pygame
        from pygame._sdl2 import controller as api
        pygame.display.init()
        pygame.joystick.init()
        api.init()
    except Exception as exc:
        emit(connected=False, error=str(exc))
        return 1

    pad = selected = None
    try:
        while True:
            pygame.event.get()
            if pad is None:
                found = list(devices(pygame, api))
                if args.list:
                    emit(devices=found)
                    return 0
                candidates = [d for d in found if d['mapped'] and (
                    d['guid'] == selected if selected else
                    args.device is None or d['index'] == args.device)]
                if len(candidates) != 1:
                    emit(connected=False, devices=found, error="select one mapped device with --device")
                    time.sleep(.25)
                    continue
                info = candidates[0]
                selected = info['guid']
                pad = api.Controller(info['index'])
            if not pad.attached():
                emit(connected=False, error="detached")
                pad.quit()
                pad = None
                continue
            emit(connected=True, **info, **read_pad(pad))
            time.sleep(.02)
    except KeyboardInterrupt:
        return 0
    except Exception as exc:
        emit(connected=False, error=str(exc))
        return 1
    finally:
        pygame.quit()


if __name__ == "__main__":
    raise SystemExit(main())
