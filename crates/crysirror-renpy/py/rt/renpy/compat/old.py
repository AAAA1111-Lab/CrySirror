# SPDX-License-Identifier: MPL-2.0
"""`renpy.display_say` of releases 4.0 - 6.3, after their `renpy/exports.py`
and 5.6 - 6.3 `renpy/character.py` (MIT).

It took style names and prefixes directly rather than a character's
argument dictionaries; here it says the line through a character built
from those arguments. Unprefixed properties style the who label.
"""
import renpy

import _crysirror_renpy
_suffix = ": " if _crysirror_renpy.version()[:2] < (5, 6) else ""
del _crysirror_renpy


def display_say(who, what,
                who_style='say_label',
                what_style='say_dialogue',
                window_style='say_window',
                who_prefix='',
                who_suffix=_suffix,
                what_prefix='',
                what_suffix='',
                interact=True,
                slow=True,
                slow_speed=None,
                slow_abortable=True,
                image=False,
                afm=True,
                ctc=None,
                ctc_position="nestled",
                all_at_once=False,
                what_properties={},
                window_properties={},
                show_function=None,
                show_args={},
                with_none=None,
                callback=None,
                **properties):

    kwargs = dict(
        who_style=who_style,
        what_style=what_style,
        window_style=window_style,
        who_prefix=who_prefix,
        who_suffix=who_suffix,
        what_prefix=what_prefix,
        what_suffix=what_suffix,
        image=image,
        ctc=ctc,
        ctc_position=ctc_position,
    )

    for k, v in properties.items():
        kwargs["who_" + k] = v
    for k, v in what_properties.items():
        kwargs["what_" + k] = v
    for k, v in window_properties.items():
        kwargs["window_" + k] = v
    for k, v in show_args.items():
        kwargs["show_" + k] = v

    if show_function is not None:
        kwargs["show_function"] = show_function
    if with_none is not None:
        kwargs["with_none"] = with_none
    if callback is not None:
        kwargs["callback"] = callback

    renpy.store.Character(who, **kwargs)(what, interact=interact)
