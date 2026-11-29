# SPDX-License-Identifier: MPL-2.0
"""The audio layer of releases before 5.1, after Ren'Py 4.x `renpy/music.py`,
`renpy/sound.py` and 4.5 - 5.0 `renpy/display/audio.py` (MIT).

pygame.mixer.music becomes numbered channel 7 and `pygame.mixer.Channel(n)`
channel n of `renpy.audio`. Through 4.7 the wanted track is
`scene_lists.music` (`(filename, loops, startpos)`) and `restore_music`
reconciles it; 4.8 - 5.0 keep the playing/queued filenames here and
`common/music.rpy` loops tracks from `music_end_event`.
"""
import renpy
import renpy.audio.audio
import renpy.audio.music

import _crysirror_renpy
_v48 = _crysirror_renpy.version()[:2] >= (4, 8)
del _crysirror_renpy

MUSIC = 7

mixer_works = None
mixer_enabled = True
playing_midi = False
fading = False
master_music_volume = 1.0

# 4.8 - 5.0.
playing_filename = None
queued_filename = None

# Through 4.7.
current_music = None


def _debug():
    return renpy.config.debug_sound


def _music_pref():
    return getattr(renpy.game.preferences, "music", True)


def _sound_pref():
    return getattr(renpy.game.preferences, "sound", True)


def init():
    # The 4.x mixer init; `renpy.audio.audio.init` has already run.
    global mixer_works
    mixer_works = bool(renpy.audio.audio.pcm_ok)


def pre_init():
    pass


def disable_mixer():
    global mixer_enabled
    if mixer_enabled:
        music_stop_raw()
    mixer_enabled = False


def enable_mixer():
    global mixer_enabled
    mixer_enabled = True


def detect_midi(fn):
    global playing_midi
    fn = fn.lower()
    playing_midi = fn.endswith(".mid") or fn.endswith(".midi")


def set_music_volume(vol):
    global master_music_volume
    master_music_volume = vol


def compute_midi_msf():
    return


def music_delay(offset):
    if not mixer_works:
        return None
    try:
        mo = renpy.audio.music.get_pos(channel=MUSIC)
    except Exception:
        mo = None
    if mo is None:
        return None
    return offset - mo


def music_stop_raw():
    try:
        renpy.audio.music.stop(channel=MUSIC)
    except Exception:
        if _debug():
            raise


def _music_playing():
    try:
        return renpy.audio.music.get_playing(channel=MUSIC)
    except Exception:
        return None


# 4.8 - 5.0 ------------------------------------------------------------------


def music_update_volume():
    if not playing_filename:
        return
    detect_midi(playing_filename)
    set_music_volume(master_music_volume)


def music_end_event():
    if not music_enabled():
        return
    try:
        global playing_filename, queued_filename, fading
        playing_filename = queued_filename
        queued_filename = None
        fading = False
        music_update_volume()
        if renpy.config.music_end_event:
            renpy.config.music_end_event()
    except Exception:
        if _debug():
            raise


def music_enabled():
    return mixer_works and mixer_enabled


def music_play(filename):
    if not music_enabled():
        return
    try:
        global playing_filename, queued_filename, fading
        playing_filename = filename
        queued_filename = None
        fading = False
        renpy.audio.music.play(filename, channel=MUSIC, loop=False)
        music_update_volume()
    except Exception:
        if _debug():
            raise


def music_queue(filename):
    if not music_enabled():
        return
    try:
        global queued_filename
        queued_filename = filename
        renpy.audio.music.queue(filename, channel=MUSIC, loop=False)
    except Exception:
        if _debug():
            raise


def _music_stop48():
    if not music_enabled():
        return
    global playing_filename, queued_filename, fading
    playing_filename = None
    queued_filename = None
    fading = False
    music_stop_raw()


def music_fadeout(seconds):
    if seconds <= 0.0:
        _music_stop48()
    if not music_enabled():
        return
    try:
        global queued_filename, fading
        queued_filename = None
        fading = True
        renpy.audio.music.stop(channel=MUSIC, fadeout=seconds)
    except Exception:
        if _debug():
            raise


def music_filenames():
    if not music_enabled():
        return None, None
    return playing_filename, queued_filename


def music_fading():
    return fading


def music_pause():
    if music_enabled():
        renpy.audio.audio.get_channel(MUSIC).pause()


def music_unpause():
    if music_enabled():
        renpy.audio.audio.get_channel(MUSIC).unpause()


def sound_enabled():
    return mixer_works and mixer_enabled


def sound_play(filename, loops=0, channel=0):
    if not sound_enabled():
        return
    try:
        c = renpy.audio.audio.get_channel(channel)
        c.dequeue()
        c.enqueue([filename] * (loops + 1), loop=loops < 0)
    except Exception:
        if _debug():
            raise


def sound_stop(channel=0):
    if not music_enabled():
        return
    try:
        renpy.audio.music.stop(channel=channel)
    except Exception:
        if _debug():
            raise


# Through 4.7 ----------------------------------------------------------------


def _scene_lists():
    return renpy.game.context().scene_lists


def music_start(filename, loops=-1, startpos=0.0):
    music_stop()
    _scene_lists().music = (filename, loops, startpos)
    restore_music()


def _music_stop47():
    _scene_lists().music = None
    restore_music()


def restore_music():
    global current_music, fading
    new_music = getattr(_scene_lists(), "music", None)
    if not _music_pref():
        new_music = None
    if current_music == new_music:
        return
    if not mixer_enabled:
        return
    if current_music:
        # A track change fades the old track out first (4.3); the next
        # call starts the new one once the channel is idle.
        current_music = None
        renpy.audio.music.stop(channel=MUSIC, fadeout=renpy.config.fade_music)
        fading = True
    elif _music_playing() is None:
        fn, loops, startpos = new_music
        fading = False
        detect_midi(fn)
        if startpos:
            fn = "<from %s>%s" % (startpos, fn)
        try:
            c = renpy.audio.audio.get_channel(MUSIC)
            c.dequeue()
            if loops < 0:
                c.enqueue([fn], loop=True)
            else:
                c.enqueue([fn] * (loops + 1), loop=False)
        except Exception:
            if _debug():
                raise
        current_music = new_music


restore = restore_music

if _v48:
    music_stop = _music_stop48
else:
    music_stop = _music_stop47


def play(fn, loops=0):
    if not fn:
        return
    if not _sound_pref():
        return
    if not mixer_enabled:
        return
    sound_play(fn, loops=loops)


def periodic():
    """Called each periodic tick: the end-of-track event of 4.8 - 5.0,
    the music reconciliation of earlier releases."""
    if mixer_works is None:
        init()
    if not mixer_works:
        return
    if _v48:
        if (playing_filename or fading) and _music_playing() is None:
            music_end_event()
    else:
        restore_music()
