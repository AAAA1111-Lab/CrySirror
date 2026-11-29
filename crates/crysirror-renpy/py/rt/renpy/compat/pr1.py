# SPDX-License-Identifier: MPL-2.0
"""Ren'Py 4 Preview Release 1, after its `renpy/exports.py`, `renpy/store.py`
and `renpy/config.py` (MIT).

4pr1 has no style system: the say and menu windows take
`config.say_window_properties` / `config.menu_window_properties`, and text
the `config.text_*` font, size, colour and drop shadow. Characters are
called through their `say` method.
"""
import renpy
import renpy.config as config
import renpy.ui as ui


_finished = False


def _default_style():
    """The `default` style the runtime's displayables need: 4pr1 lays
    children out from their top left and text from `config.text_*`."""
    style = renpy.store.style
    try:
        d = style.default
    except Exception:
        style.create("default", None, "The default style.")
        d = style.default
    d.font = config.text_font
    d.size = config.text_size
    d.color = config.text_color
    d.drop_shadow = config.text_dropshadow_offset
    d.drop_shadow_color = config.text_dropshadow_color
    d.background = None
    d.xpadding = d.ypadding = 0
    d.xmargin = d.ymargin = 0
    d.xfill = d.yfill = False
    d.xminimum = d.yminimum = 0
    d.xpos = d.ypos = 0
    d.xanchor = "left"
    d.yanchor = "top"


def finish():
    """`config.finish()`: the window properties, set once init is done."""
    global _finished
    if _finished:
        return
    _finished = True
    _default_style()
    from renpy.display.imagelike import Solid
    props = dict(
        background=Solid((0, 0, 128, 128)),
        xpadding=10,
        ypadding=5,
        xmargin=10,
        ymargin=5,
        xfill=True,
        yfill=False,
        yminimum=150,
    )
    if getattr(config, "say_window_properties", None) is None:
        config.say_window_properties = dict(props)
    if getattr(config, "menu_window_properties", None) is None:
        config.menu_window_properties = dict(props)


def _text_properties(color=None):
    rv = dict(style="default")
    if color is not None:
        rv["color"] = color
    return rv


def _window(name):
    finish()
    # The display places each screen-list entry bottom centre.
    props = dict(xpos=0.5, xanchor="center", ypos=1.0, yanchor="bottom")
    props.update(getattr(config, name))
    ui.window(style="default", **props)


class Character(renpy.object.Object):

    def __init__(self, name, color=None):
        self.name = name
        self.color = color or config.text_color

    def say(self, what):
        display_say(self.name, what, color=self.color)

    def __call__(self, what, interact=True, *args, **kwargs):
        self.say(what)


def say(who, what, interact=True, *args, **kwargs):
    what = what % renpy.store.__dict__
    if who is None or isinstance(who, str):
        display_say(who, what)
    else:
        who.say(what)


def display_say(who, what, color=None):
    if who is None:
        who = ""
    else:
        who = who + ": "

    _window("say_window_properties")
    ui.vbox(style="default", spacing=10)
    ui.text(who, **_text_properties(color))
    ui.text(what, **_text_properties())
    ui.close()
    ui.saybehavior()
    ui.interact()
    renpy.exports.checkpoint()


def display_menu(items, *args, **kwargs):
    _window("menu_window_properties")
    ui.vbox(style="default")
    for label, value in items:
        if value is None:
            ui.text(label, **_text_properties())
            continue
        ui.textbutton(
            label,
            clicked=ui.returns(value),
            style="default",
            text_style="default",
            text_color=config.menu_unselected_color,
            text_hover_color=config.menu_selected_color)
    ui.close()
    rv = ui.interact()
    renpy.exports.checkpoint()
    return rv
