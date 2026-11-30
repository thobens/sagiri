# Starts the systemd user unit sagiri-session.service in an X session, if the user enabled
# it.
#
# Not run on its own: the X session start-up sources every executable file of
# /etc/X11/xinit/xinitrc.d in name order (xinitrc, and the session wrappers of display
# managers such as LightDM and SDDM). The number is above 50 so that 50-systemd-user.sh has
# imported DISPLAY and XAUTHORITY into the user manager first; the unit needs them.
#
# A session that reaches graphical-session.target starts the unit through that target as
# well; the second start finds it running. This file is for the sessions that never reach
# the target, such as a plain window manager behind a display manager.
#
# The sourcing shell goes on whatever happens: no output, no exit, no set, no variables,
# and the last command succeeds, also under `set -eu`.
if command -v systemctl >/dev/null 2>&1 &&
    systemctl --user --quiet is-enabled sagiri-session.service >/dev/null 2>&1; then
    # A unit that ended as failed at the last logout may have its start limit used up.
    systemctl --user reset-failed sagiri-session.service >/dev/null 2>&1 || :
    systemctl --user --no-block start sagiri-session.service >/dev/null 2>&1 || :
fi
