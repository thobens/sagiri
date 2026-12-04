# Build and install tasks for Sagiri. GNU Make.
# The quality gate is scripts/check.sh; `make check` only delegates to it.

CARGO       ?= cargo
CARGO_FLAGS ?= --locked
PREFIX      ?= /usr/local
DESTDIR     ?=
USERUNITDIR ?= $(PREFIX)/lib/systemd/user
BINS        := sagiri sagiri-cli sagiri-session

# TARGET is a Rust target triple; empty means the host. It is taken from the command line
# (`make release TARGET=<triple>`), otherwise from CARGO_BUILD_TARGET, which cargo follows
# without the Makefile's help. An environment variable named TARGET is ignored: the release
# workflow sets one for the archive name and builds natively. The triple in use is kept in
# TRIPLE, so that TARGET itself is never assigned here and the recipes see it as it came.
# An empty `TARGET=` on the command line counts as not set, like an empty
# CARGO_BUILD_TARGET, because cargo still follows CARGO_BUILD_TARGET then.
ifneq ($(and $(filter command line,$(origin TARGET)),$(TARGET)),)
TRIPLE        := $(TARGET)
TARGET_SOURCE := command line
else ifneq ($(CARGO_BUILD_TARGET),)
TRIPLE        := $(CARGO_BUILD_TARGET)
TARGET_SOURCE := CARGO_BUILD_TARGET
else
TRIPLE        :=
TARGET_SOURCE := not set, the host
endif

# With a leading space, so that the commands without TARGET stay as they were.
empty       :=
space       := $(empty) $(empty)
TARGET_FLAG := $(if $(TRIPLE),$(space)--target $(TRIPLE))

ifneq ($(CARGO_TARGET_DIR),)
OUT_DIR := $(CARGO_TARGET_DIR)
else
OUT_DIR := target
endif
RELEASE_DIR := $(OUT_DIR)/$(if $(TRIPLE),$(TRIPLE)/)release

# A leading `~` in PREFIX is expanded here, because shells such as zsh pass
# `PREFIX=~/.local` through unexpanded and a non-empty DESTDIR would hide it from the
# recipe shell.
PREFIX_DIR := $(patsubst ~/%,$(HOME)/%,$(patsubst ~,$(HOME),$(PREFIX)))
BINDIR     := $(DESTDIR)$(PREFIX_DIR)/bin

# The systemd user unit is installed for Linux binaries only: with a TARGET if the
# operating system part of the triple is `linux`, without one if `uname -s` says Linux.
# The test takes the third `-` field and so expects the form arch-vendor-os[-env], which
# every Rust target for Linux has (`x86_64-unknown-linux-gnu`). In the vendor-less
# triples of Android (`aarch64-linux-android`) the third field is `android`, so they get
# no unit, as intended. Its ExecStart= names the binary at run time, so @BINDIR@ is
# replaced by the path without DESTDIR. The replacement is escaped for the sed expression
# of `install` (backslash, `&` and the delimiter `|`).
ifneq ($(TRIPLE),)
UNIT_OS         := $(if $(filter linux,$(word 3,$(subst -, ,$(TRIPLE)))),Linux)
else
UNIT_OS         := $(shell uname -s)
endif
USERUNITDIR_DIR := $(patsubst ~/%,$(HOME)/%,$(patsubst ~,$(HOME),$(USERUNITDIR)))
UNIT_SRC        := packaging/systemd/sagiri-session.service.in
UNIT_FILE       := $(DESTDIR)$(USERUNITDIR_DIR)/sagiri-session.service
UNIT_BINDIR     := $(subst |,\|,$(subst &,\&,$(subst \,\\,$(PREFIX_DIR)/bin)))

# The X session fragment starts the enabled unit in a session that never reaches
# graphical-session.target. It is installed with the unit, to XINITRCDIR, which the X
# session start-up sources. That directory is outside the prefix, so the default is set for
# the two system prefixes only; an empty XINITRCDIR installs no fragment. One trailing
# slash is ignored for the match (`/usr/` counts as `/usr`); other spellings do not match.
ifneq ($(filter /usr /usr/local,$(patsubst %/,%,$(PREFIX_DIR))),)
XINITRCDIR      ?= /etc/X11/xinit/xinitrc.d
else
XINITRCDIR      ?=
endif
XINITRCDIR_DIR  := $(patsubst ~/%,$(HOME)/%,$(patsubst ~,$(HOME),$(XINITRCDIR)))
XSESSION_SRC    := packaging/xsession/90-sagiri-session.sh
XSESSION_FILE   := $(DESTDIR)$(XINITRCDIR_DIR)/90-sagiri-session.sh

.DEFAULT_GOAL := all

.PHONY: all build release $(BINS) install uninstall pkg check audit clean help

all: release

build:
	$(CARGO) build $(CARGO_FLAGS)$(TARGET_FLAG) --workspace

release:
	$(CARGO) build $(CARGO_FLAGS) --release$(TARGET_FLAG) -p sagiri $(addprefix --bin ,$(BINS))

$(BINS):
	$(CARGO) build $(CARGO_FLAGS) --release$(TARGET_FLAG) -p sagiri --bin $@

# Never builds: `sudo make install` must not leave root-owned files in the target directory.
# The directory is created with `install -d`: `install -D` creates it with GNU coreutils
# only, the `install` of macOS takes `-D` as an option with an argument and creates nothing.
install:
	@for bin in $(BINS); do \
		if [ ! -x '$(RELEASE_DIR)'/"$$bin" ]; then \
			echo "missing $(RELEASE_DIR)/$$bin: run 'make release$(if $(TRIPLE), TARGET=$(TRIPLE))' first" >&2; \
			exit 1; \
		fi; \
	done
	install -d '$(BINDIR)'
	$(foreach b,$(BINS),install -m 755 '$(RELEASE_DIR)/$(b)' '$(BINDIR)/$(b)' &&) true
ifeq ($(UNIT_OS),Linux)
	install -d '$(DESTDIR)$(USERUNITDIR_DIR)'
	sed 's|@BINDIR@|$(UNIT_BINDIR)|g' '$(UNIT_SRC)' > '$(UNIT_FILE).tmp' || \
		{ rm -f '$(UNIT_FILE).tmp'; exit 1; }
	chmod 644 '$(UNIT_FILE).tmp'
	mv -f '$(UNIT_FILE).tmp' '$(UNIT_FILE)'
ifneq ($(XINITRCDIR_DIR),)
	install -d '$(DESTDIR)$(XINITRCDIR_DIR)'
	install -m 755 '$(XSESSION_SRC)' '$(XSESSION_FILE)'
endif
ifeq ($(DESTDIR),)
	@echo 'Load the installed unit with: systemctl --user daemon-reload'
	@echo 'Enable the unit with: systemctl --user enable --now sagiri-session.service'
	@echo 'If it is already running, restart it with: systemctl --user restart sagiri-session.service'
endif
endif

uninstall:
	rm -f $(foreach b,$(BINS),'$(BINDIR)/$(b)')
ifeq ($(UNIT_OS),Linux)
	rm -f '$(UNIT_FILE)'
ifneq ($(XINITRCDIR_DIR),)
	rm -f '$(XSESSION_FILE)'
endif
endif

# Packages the published release that packaging/arch/PKGBUILD names: makepkg downloads its
# Linux archive, checks the pinned checksum and packages the files. Nothing is built from
# the checkout. PKGEXT and PKGDEST are fixed so that the package name and location do not
# depend on the local makepkg.conf.
pkg:
	cd packaging/arch && PKGDEST="$$PWD" PKGEXT=.pkg.tar.zst makepkg -f

check:
	scripts/check.sh

audit:
	scripts/audit.sh

clean:
	$(CARGO) clean

help:
	@echo 'Targets:'
	@echo '  all             default, same as release'
	@echo '  build           debug build of the workspace'
	@echo '  release         release build of sagiri, sagiri-cli and sagiri-session'
	@echo '  sagiri          release build of that binary only'
	@echo '  sagiri-cli      release build of that binary only'
	@echo '  sagiri-session  release build of that binary only'
	@echo '  install         copy the release binaries to $$(DESTDIR)$$(PREFIX)/bin (does not build);'
	@echo '                  for Linux also the systemd user unit to $$(DESTDIR)$$(USERUNITDIR)'
	@echo '                  and the X session fragment to $$(DESTDIR)$$(XINITRCDIR)'
	@echo '  uninstall       remove them, the unit and the fragment from there'
	@echo '  pkg             download the published release that the PKGBUILD names and'
	@echo '                  package it for Arch Linux in packaging/arch (makepkg -f);'
	@echo '                  builds nothing from the checkout'
	@echo '  check           run scripts/check.sh'
	@echo '  audit           run scripts/audit.sh (cargo auditable build, cargo audit bin)'
	@echo '  clean           cargo clean'
	@echo '  help            print this help'
	@echo ''
	@echo 'Variables:'
	@echo '  CARGO        = $(CARGO)'
	@echo '  CARGO_FLAGS  = $(CARGO_FLAGS)'
	@echo '  PREFIX       = $(PREFIX)'
	@echo '                 a leading ~ or ~/ means $$HOME; ~user is not expanded'
	@echo '  DESTDIR      = $(DESTDIR)'
	@echo '  USERUNITDIR  = $(USERUNITDIR)'
	@echo '                 same ~ expansion as PREFIX; for an install into the home'
	@echo '                 directory use ~/.local/share/systemd/user'
	@echo '  XINITRCDIR   = $(XINITRCDIR)'
	@echo '                 X session fragment that starts the enabled unit; default'
	@echo '                 /etc/X11/xinit/xinitrc.d if PREFIX is /usr or /usr/local (a'
	@echo '                 trailing / allowed), else empty. Empty installs no fragment.'
	@echo '                 Same ~ expansion as PREFIX'
	@echo '  TARGET       = $(TRIPLE)'
	@echo '                 Rust target triple, from: $(TARGET_SOURCE). Set on the command'
	@echo '                 line, else taken from CARGO_BUILD_TARGET, else empty for the'
	@echo '                 host. An environment variable TARGET is ignored'
	@echo '  BINS         = $(BINS)'
	@echo '  binaries in  $(RELEASE_DIR)'
	@echo '               (CARGO_TARGET_DIR or target, then TARGET if set, then release)'
	@echo 'Paths must not contain a single quote.'
