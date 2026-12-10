#!/usr/bin/env python3
"""
Responsive Curses TUI Playground for PromptBuilder.
Supports horizontal (landscape) and vertical (portrait) terminal layouts,
interactive slot value browsing/selection, slot locking, live theme ratio
blending, and instant export.
"""

import argparse
import curses
import json
from pathlib import Path
import re
import shutil
import subprocess
import textwrap
from typing import Any, Dict, List, Optional, Tuple

from prompt_builder import PromptBuilder


class SlotInstance:
    def __init__(
        self,
        index: int,
        slot_key: str,
        modifiers: List[str],
        raw_value: str,
        rendered_value: str,
        locked: bool = False,
    ):
        self.index = index
        self.slot_key = slot_key
        self.modifiers = modifiers
        self.raw_value = raw_value
        self.rendered_value = rendered_value
        self.locked = locked


class PromptTUI:
    LENGTHS = ["simple", "short", "medium", "long", "max"]

    def __init__(
        self,
        grammar_path: str = "grammar.json",
        vocab_path: str = "vocab.json",
        themes_path: str = "themes.json",
        color_mode: str = "auto",
        auto_clip: bool = False,
        initial_theme: Optional[str] = None,
        secondary_theme: Optional[str] = None,
        blend_ratio: float = 0.70,
        initial_length: str = "long",
        group_only: bool = False,
        exclude_artists: bool = False,
        extra_exclude_tags: Optional[set] = None,
        seed: Optional[int] = None,
        tag_balance: float = 0.55,
        initial_template: Optional[str] = None,
        favorites_base: str = "favorites",
    ):
        self.builder = PromptBuilder(
            grammar_path=grammar_path,
            vocab_path=vocab_path,
            themes_path=themes_path,
            seed=seed,
            tag_balance=tag_balance,
        )
        self.theme_names = ["none", "random", "random:2"] + sorted(
            self.builder.themes.keys()
        )
        self.color_mode = color_mode
        self.use_colors = True
        self.auto_clip = auto_clip

        self.primary_idx = 1  # default: "random"
        self.secondary_idx = 0  # default: "none"
        self.primary_ratio = max(0.05, min(0.95, round(blend_ratio, 2)))
        if initial_theme and initial_theme in self.theme_names:
            self.primary_idx = self.theme_names.index(initial_theme)
        if secondary_theme and secondary_theme in self.theme_names:
            self.secondary_idx = self.theme_names.index(secondary_theme)

        self.length_idx = self.LENGTHS.index(initial_length) if initial_length in self.LENGTHS else 2
        self.exclude_artists = exclude_artists
        self.group_only = group_only
        self.extra_exclude_tags = extra_exclude_tags or set()
        self.favorites_base = favorites_base

        self.template: str = ""
        self.slots: List[SlotInstance] = []
        self.selected_slot: int = 0
        self.prompt_text: str = ""
        self.active_theme_label: str = "random"
        self.status_msg: str = "Ready. [Enter] Browse Slot Values | [v] Reroll Slot | [?] Help"
        self.show_help: bool = False
        self.saved_count: int = 0

        # Inline Slot Value Browser Modal State
        self.picker_active: bool = False
        self.picker_candidates: List[Dict[str, Any]] = []
        self.picker_filtered: List[Dict[str, Any]] = []
        self.picker_cursor: int = 0
        self.picker_query: str = ""

        if initial_template:
            self.template = initial_template
            weighted = self.builder.resolve_themes(self._build_theme_spec())
            self.active_theme_label = (
                " + ".join(f"{n} ({r:.0%})" for n, r in weighted) if weighted else "none"
            )
            self.reroll_unlocked_slots(weighted=weighted)
            if self.auto_clip:
                self.copy_to_clipboard(silent=True)
        else:
            self.roll_all()

    def _build_theme_spec(self) -> Optional[str]:
        t1 = self.theme_names[self.primary_idx]
        t2 = self.theme_names[self.secondary_idx]
        if t1 == "none" and t2 == "none":
            return None
        if t1 == "none":
            return t2
        if t2 == "none" or t1 == t2:
            return t1
        r1 = round(self.primary_ratio, 2)
        r2 = round(1.0 - r1, 2)
        return f"{t1}:{r1}+{t2}:{r2}"

    def _render_from_slots(self) -> str:
        """Reconstructs the final cleaned prompt from the current template and SlotInstances."""
        slot_iter = iter(self.slots)

        def repl(_match: re.Match) -> str:
            inst = next(slot_iter)
            return inst.rendered_value

        filled = self.builder._slot_pattern.sub(repl, self.template)
        return self.builder._clean_prose(filled)

    def _pick_slot_value(
        self,
        slot_key: str,
        modifiers: List[str],
        vocab: Dict[str, Any],
        used_values: set,
        prefer_long: bool,
    ) -> Tuple[str, str]:
        candidates = vocab.get(slot_key, [])
        if not candidates:
            return slot_key, slot_key

        unused = [c for c in candidates if c["value"].lower() not in used_values]
        pool = unused if unused else candidates

        if prefer_long:
            weighted_pool = []
            for item in pool:
                wc = len(item["value"].split())
                boosted = dict(item)
                boosted["weight"] = boosted.get("weight", 1.0) * (1.0 + 0.5 * wc)
                weighted_pool.append(boosted)
            pool = weighted_pool

        chosen_entry = self.builder._weighted_choice_entry(pool)
        raw_val = chosen_entry["value"]
        used_values.add(raw_val.lower())
        rendered = self.builder._apply_modifiers(raw_val, modifiers)
        return raw_val, rendered

    def roll_all(self) -> None:
        """Generates a brand-new template and fills all slots."""
        spec = self._build_theme_spec()
        weighted = self.builder.resolve_themes(spec)
        length = self.LENGTHS[self.length_idx]

        self.template = self.builder.build_template(
            length=length,
            weighted_themes=weighted,
            extra_exclude_tags=self.extra_exclude_tags,
            exclude_artists=self.exclude_artists,
            group_only=self.group_only,
        )
        self.active_theme_label = (
            " + ".join(f"{n} ({r:.0%})" for n, r in weighted) if weighted else "none"
        )
        self.reroll_unlocked_slots(weighted=weighted)
        if self.auto_clip:
            self.copy_to_clipboard(silent=True)

    def reroll_unlocked_slots(
        self, weighted: Optional[List[Tuple[str, float]]] = None
    ) -> None:
        """Rerolls all unlocked slots while keeping locked slot values intact."""
        if weighted is None:
            weighted = self.builder.resolve_themes(self._build_theme_spec())
            self.active_theme_label = (
                " + ".join(f"{n} ({r:.0%})" for n, r in weighted)
                if weighted
                else "none"
            )

        _, vocab = self.builder._apply_themes(
            weighted,
            extra_exclude_tags=self.extra_exclude_tags,
            exclude_artists=self.exclude_artists,
            group_only=self.group_only,
        )
        prefer_long = self.LENGTHS[self.length_idx] == "max"

        matches = list(self.builder._slot_pattern.finditer(self.template))
        old_by_idx = {s.index: s for s in self.slots}
        used_values = {
            s.raw_value.lower()
            for s in self.slots
            if s.locked and s.index < len(matches)
        }

        new_slots: List[SlotInstance] = []
        for idx, m in enumerate(matches):
            slot_key = m.group(1)
            mods = [x for x in m.group(2).split(".") if x]
            prev = old_by_idx.get(idx)

            if prev and prev.locked and prev.slot_key == slot_key:
                new_slots.append(prev)
            else:
                raw_val, rendered = self._pick_slot_value(
                    slot_key, mods, vocab, used_values, prefer_long
                )
                new_slots.append(
                    SlotInstance(idx, slot_key, mods, raw_val, rendered, locked=False)
                )

        self.slots = new_slots
        if self.slots:
            self.selected_slot = max(0, min(self.selected_slot, len(self.slots) - 1))
        else:
            self.selected_slot = 0
        self.prompt_text = self._render_from_slots()

    def reroll_single_slot(self) -> None:
        """Randomly rerolls only the currently highlighted slot."""
        if not self.slots:
            return
        target = self.slots[self.selected_slot]
        if target.locked:
            self.status_msg = f"Slot #{target.index + 1} {{{target.slot_key}}} is locked! Press [l] to unlock."
            return

        weighted = self.builder.resolve_themes(self._build_theme_spec())
        _, vocab = self.builder._apply_themes(
            weighted,
            extra_exclude_tags=self.extra_exclude_tags,
            exclude_artists=self.exclude_artists,
            group_only=self.group_only,
        )
        prefer_long = self.LENGTHS[self.length_idx] == "max"
        used_values = {
            s.raw_value.lower()
            for s in self.slots
            if s.index != target.index
        }
        raw_val, rendered = self._pick_slot_value(
            target.slot_key, target.modifiers, vocab, used_values, prefer_long
        )
        target.raw_value = raw_val
        target.rendered_value = rendered
        self.prompt_text = self._render_from_slots()
        self.status_msg = f"Rerolled {{{target.slot_key}}} -> \"{rendered}\""

    def open_slot_picker(self) -> None:
        """Opens the interactive popup browser for the currently selected slot."""
        if not self.slots:
            return
        target = self.slots[self.selected_slot]
        weighted = self.builder.resolve_themes(self._build_theme_spec())
        _, vocab = self.builder._apply_themes(
            weighted,
            extra_exclude_tags=self.extra_exclude_tags,
            exclude_artists=self.exclude_artists,
            group_only=self.group_only,
        )
        entries = vocab.get(target.slot_key, [])
        if not entries:
            self.status_msg = f"No entries found for {{{target.slot_key}}}."
            return

        # Sort candidates by active theme-adjusted weight descending, then alphabetically
        sorted_entries = sorted(
            entries,
            key=lambda e: (-float(e.get("weight", 1.0)), e.get("value", "").lower()),
        )
        self.picker_candidates = sorted_entries
        self.picker_query = ""
        self.picker_filtered = list(sorted_entries)
        self.picker_cursor = 0

        # Pre-select the currently active value if present in the list
        for i, item in enumerate(self.picker_filtered):
            if item["value"].lower() == target.raw_value.lower():
                self.picker_cursor = i
                break

        self.picker_active = True
        self.status_msg = f"Browsing {{{target.slot_key}}}: type to filter, [Enter] pick & lock, [Esc] cancel."

    def _update_picker_filter(self) -> None:
        q = self.picker_query.strip().lower()
        if not q:
            self.picker_filtered = list(self.picker_candidates)
        else:
            self.picker_filtered = [
                item
                for item in self.picker_candidates
                if q in item.get("value", "").lower()
                or any(q in t.lower() for t in item.get("tags", []))
            ]
        self.picker_cursor = 0

    def _commit_picker_choice(self) -> None:
        if not self.picker_filtered or not self.slots:
            self.picker_active = False
            return
        chosen = self.picker_filtered[self.picker_cursor]
        target = self.slots[self.selected_slot]
        raw_val = chosen["value"]
        rendered = self.builder._apply_modifiers(raw_val, target.modifiers)

        target.raw_value = raw_val
        target.rendered_value = rendered
        target.locked = True  # Auto-lock manual user picks
        self.prompt_text = self._render_from_slots()
        self.picker_active = False
        self.status_msg = f"Selected & LOCKED {{{target.slot_key}}} -> \"{rendered}\""

    def toggle_slot_lock(self) -> None:
        if not self.slots:
            return
        target = self.slots[self.selected_slot]
        target.locked = not target.locked
        state = "LOCKED" if target.locked else "UNLOCKED"
        self.status_msg = f"{state} slot #{target.index + 1} {{{target.slot_key}}}"

    def save_favorite(self) -> None:
        jsonl_path = Path(f"{self.favorites_base}.jsonl")
        txt_path = Path(f"{self.favorites_base}.txt")
        record = {
            "seed": self.builder.seed,
            "length": self.LENGTHS[self.length_idx],
            "theme": self.active_theme_label,
            "word_count": len(self.prompt_text.split()),
            "group_only": self.group_only,
            "exclude_artists": self.exclude_artists,
            "template": self.template,
            "prompt": self.prompt_text,
        }
        with open(jsonl_path, "a", encoding="utf-8") as f:
            f.write(json.dumps(record, ensure_ascii=False) + "\n")
        with open(txt_path, "a", encoding="utf-8") as f:
            f.write(self.prompt_text + "\n")
        self.saved_count += 1
        if self.auto_clip:
            self.copy_to_clipboard(silent=True)
            self.status_msg = f"Saved favorite #{self.saved_count} & copied to clipboard!"
        else:
            self.status_msg = f"Saved favorite #{self.saved_count} to {txt_path} & {jsonl_path}!"

    def copy_to_clipboard(self, silent: bool = False) -> bool:
        for cmd in (
            ["pbcopy"],
            ["wl-copy"],
            ["xclip", "-selection", "clipboard"],
            ["xsel", "--clipboard", "--input"],
        ):
            if shutil.which(cmd[0]):
                try:
                    subprocess.run(
                        cmd, input=self.prompt_text.encode("utf-8"), check=True
                    )
                    if not silent:
                        self.status_msg = f"Copied prompt ({len(self.prompt_text.split())} words) via {cmd[0]}!"
                    return True
                except Exception:
                    pass
        if not silent:
            self.status_msg = "No system clipboard tool found (pbcopy/wl-copy/xclip). Press [s] to save."
        return False

    def search_theme(self, stdscr, is_secondary: bool = False) -> None:
        h, w = stdscr.getmaxyx()
        curses.echo()
        curses.curs_set(1)
        label = (
            "Secondary Theme filter: " if is_secondary else "Primary Theme filter: "
        )
        stdscr.attron(curses.color_pair(4) | curses.A_BOLD)
        stdscr.addstr(h - 1, 0, " " * (w - 1))
        stdscr.addstr(h - 1, 1, label[: w - 2])
        stdscr.attroff(curses.color_pair(4) | curses.A_BOLD)
        stdscr.refresh()

        try:
            query_bytes = stdscr.getstr(h - 1, min(len(label) + 1, w - 2), 40)
            query = query_bytes.decode("utf-8", errors="ignore").strip().lower()
        except Exception:
            query = ""
        finally:
            curses.noecho()
            curses.curs_set(0)

        if not query:
            self.status_msg = "Theme search cancelled."
            return

        matches = [
            i for i, name in enumerate(self.theme_names) if query in name.lower()
        ]
        if not matches:
            self.status_msg = f"No theme matching '{query}'."
            return

        if is_secondary:
            self.secondary_idx = matches[0]
        else:
            self.primary_idx = matches[0]
        self.roll_all()
        self.status_msg = (
            f"Matched '{self.theme_names[matches[0]]}' ({len(matches)} matches)."
        )

    # --------------------------------------------------------------------------
    # RESPONSIVE DRAWING ENGINE (ADAPTS TO LANDSCAPE & PORTRAIT TERMINALS)
    # --------------------------------------------------------------------------
    @staticmethod
    def _safe_addstr(win, y: int, x: int, text: str, attr: int = 0) -> None:
        max_y, max_x = win.getmaxyx()
        if y < 0 or y >= max_y or x < 0 or x >= max_x:
            return
        avail = max_x - x - 1
        if avail <= 0:
            return
        try:
            win.addstr(y, x, text[:avail], attr)
        except curses.error:
            pass

    def _draw_box(
        self, win, y: int, x: int, h: int, w: int, title: str, color_pair: int = 1
    ) -> None:
        max_y, max_x = win.getmaxyx()
        if h < 3 or w < 4 or y >= max_y or x >= max_x:
            return
        h = min(h, max_y - y)
        w = min(w, max_x - x)

        attr = curses.color_pair(color_pair)
        self._safe_addstr(win, y, x, "┌" + "─" * (w - 2) + "┐", attr)
        for row in range(1, h - 1):
            self._safe_addstr(win, y + row, x, "│", attr)
            self._safe_addstr(win, y + row, x + w - 1, "│", attr)
        self._safe_addstr(win, y + h - 1, x, "└" + "─" * (w - 2) + "┘", attr)

        if title and w > 6:
            t_str = f" {title[:w - 6]} "
            self._safe_addstr(win, y, x + 2, t_str, attr | curses.A_BOLD)

    def draw(self, stdscr) -> None:
        stdscr.erase()
        h, w = stdscr.getmaxyx()

        if h < 14 or w < 36:
            self._safe_addstr(
                stdscr, 0, 0, "Terminal too small! Resize to >= 36x14.", curses.A_BOLD
            )
            stdscr.refresh()
            return

        is_landscape = (w >= 104) and (w > h * 1.45)
        mode_tag = "LANDSCAPE" if is_landscape else "PORTRAIT"

        header = f" PROMPT BUILDER TUI [{mode_tag} {w}x{h}]  |  Saved: {self.saved_count} "
        stdscr.attron(curses.color_pair(4) | curses.A_BOLD)
        self._safe_addstr(
            stdscr, 0, 0, header.ljust(w - 1), curses.color_pair(4) | curses.A_BOLD
        )
        stdscr.attroff(curses.color_pair(4) | curses.A_BOLD)

        if self.show_help:
            self._draw_help_overlay(stdscr, h, w)
            stdscr.refresh()
            return

        body_top = 1
        body_h = h - 3

        if is_landscape:
            left_w = max(38, min(48, int(w * 0.38)))
            right_w = w - left_w
            ctrl_h = 10
            slots_h = body_h - ctrl_h

            self._draw_controls_panel(stdscr, body_top, 0, ctrl_h, left_w)
            self._draw_slots_panel(stdscr, body_top + ctrl_h, 0, slots_h, left_w)
            self._draw_prompt_panel(stdscr, body_top, left_w, body_h, right_w)
        else:
            ctrl_h = 7 if h < 28 else 8
            remaining = body_h - ctrl_h
            prompt_h = max(7, int(remaining * 0.54))
            slots_h = remaining - prompt_h

            self._draw_controls_panel(stdscr, body_top, 0, ctrl_h, w, compact=True)
            self._draw_prompt_panel(stdscr, body_top + ctrl_h, 0, prompt_h, w)
            self._draw_slots_panel(stdscr, body_top + ctrl_h + prompt_h, 0, slots_h, w)

        if self.picker_active:
            self._draw_slot_picker_modal(stdscr, h, w, is_landscape)

        if self.picker_active:
            hints = "[Up/Down] Navigate  [Type] Filter Values/Tags  [Backspace] Delete  [Enter] Pick & Lock  [Esc] Cancel"
        elif w >= 98:
            hints = "[Space] Roll  [r] Reroll Vocab  [Enter] Browse Slot  [v] Reroll Slot  [l] Lock  [t/T] Theme  [/] Search  [s] Save  [?] Help  [q] Quit"
        else:
            hints = "[Spc]Roll [r]Vocab [Ent]Pick [v]Reroll [l]Lock [t/T]Theme [/]Find [s]Save [?]Help [q]Quit"

        self._safe_addstr(stdscr, h - 2, 0, hints.ljust(w - 1), curses.color_pair(3))
        self._safe_addstr(
            stdscr, h - 1, 1, self.status_msg, curses.color_pair(2) | curses.A_BOLD
        )
        stdscr.refresh()

    def _draw_slot_picker_modal(
        self, win, h: int, w: int, is_landscape: bool
    ) -> None:
        """Draws a responsive centered modal for browsing and selecting slot values."""
        target = self.slots[self.selected_slot]
        if is_landscape:
            modal_w = min(w - 8, 86)
            modal_h = min(h - 4, 24)
        else:
            modal_w = max(32, w - 4)
            modal_h = max(10, h - 4)

        top = max(1, (h - modal_h) // 2)
        left = max(1, (w - modal_w) // 2)

        # Clear interior background so underlying panels don't bleed through
        for r in range(top, min(h - 2, top + modal_h)):
            self._safe_addstr(win, r, left, " " * (modal_w - 1), 0)

        title = f"PICK {{{target.slot_key}}} ({len(self.picker_filtered)}/{len(self.picker_candidates)})"
        self._draw_box(win, top, left, modal_h, modal_w, title, color_pair=4)

        inner_w = modal_w - 4
        # Filter input bar
        filter_line = f"Filter: {self.picker_query}_"
        self._safe_addstr(
            win,
            top + 1,
            left + 2,
            filter_line.ljust(inner_w)[:inner_w],
            curses.color_pair(3) | curses.A_BOLD,
        )
        self._safe_addstr(
            win, top + 2, left + 2, "─" * inner_w, curses.color_pair(1)
        )

        list_top = top + 3
        list_h = modal_h - 4
        if list_h <= 0 or inner_w <= 6:
            return

        if not self.picker_filtered:
            self._safe_addstr(
                win,
                list_top,
                left + 2,
                "No matching entries. Press Backspace to clear filter.",
                curses.color_pair(3),
            )
            return

        start = 0
        if self.picker_cursor >= list_h:
            start = self.picker_cursor - list_h + 1

        for row_idx in range(list_h):
            idx = start + row_idx
            if idx >= len(self.picker_filtered):
                break
            entry = self.picker_filtered[idx]
            is_sel = idx == self.picker_cursor
            is_curr = entry["value"].lower() == target.raw_value.lower()

            weight_val = float(entry.get("weight", 1.0))
            tags = entry.get("tags", [])
            tag_str = f" ({', '.join(tags[:4])})" if tags and inner_w >= 48 else ""
            marker = "*" if is_curr else " "
            row_text = f"{marker}[{weight_val:4.2f}] {entry['value']}{tag_str}"

            attr = (
                curses.color_pair(4) | curses.A_BOLD
                if is_sel
                else (curses.color_pair(2) | curses.A_BOLD if is_curr else 0)
            )
            self._safe_addstr(
                win,
                list_top + row_idx,
                left + 2,
                row_text.ljust(inner_w)[:inner_w],
                attr,
            )

    def _draw_controls_panel(
        self, win, y: int, x: int, h: int, w: int, compact: bool = False
    ) -> None:
        self._draw_box(win, y, x, h, w, "CONFIGURATION", color_pair=1)
        t1 = self.theme_names[self.primary_idx]
        t2 = self.theme_names[self.secondary_idx]
        ratio_pct = f"{int(round(self.primary_ratio * 100))}/{int(round((1.0 - self.primary_ratio) * 100))}"
        length = self.LENGTHS[self.length_idx].upper()
        grp = "ON" if self.group_only else "OFF"
        art = "NO-ARTISTS" if self.exclude_artists else "ALL"

        if compact and w < 68:
            self._safe_addstr(win, y + 1, x + 2, f"Theme 1 [t]: {t1}")
            self._safe_addstr(
                win, y + 2, x + 2, f"Theme 2 [T]: {t2} ({ratio_pct}) [+/-]"
            )
            self._safe_addstr(
                win, y + 3, x + 2, f"Len [m]: {length} | Grp [g]: {grp}"
            )
            self._safe_addstr(win, y + 4, x + 2, f"Artists [a]: {art}")
        else:
            self._safe_addstr(win, y + 1, x + 2, f"Primary [t]  : {t1}", curses.A_BOLD)
            self._safe_addstr(
                win,
                y + 2,
                x + 2,
                f"Secondary [T]: {t2}  (Ratio [+/-]: {ratio_pct})",
            )
            self._safe_addstr(
                win,
                y + 3,
                x + 2,
                f"Length [m]   : {length}   |   Group-Only [g]: {grp}",
            )
            self._safe_addstr(win, y + 4, x + 2, f"Artists [a]  : {art}")
            if h >= 8:
                self._safe_addstr(
                    win,
                    y + 5,
                    x + 2,
                    f"Active Blend : {self.active_theme_label}",
                    curses.color_pair(3),
                )
            if h >= 9:
                wc = len(self.prompt_text.split())
                locked_cnt = sum(1 for s in self.slots if s.locked)
                self._safe_addstr(
                    win,
                    y + 6,
                    x + 2,
                    f"Stats        : {wc} words | {len(self.slots)} slots ({locked_cnt} locked)",
                )

    def _draw_slots_panel(self, win, y: int, x: int, h: int, w: int) -> None:
        self._draw_box(
            win,
            y,
            x,
            h,
            w,
            f"SLOTS ({len(self.slots)}) - [Ent] Browse [v] Reroll [l] Lock",
            color_pair=1,
        )
        inner_h = h - 2
        inner_w = w - 4
        if inner_h <= 0 or inner_w <= 5 or not self.slots:
            return

        start = 0
        if self.selected_slot >= inner_h:
            start = self.selected_slot - inner_h + 1

        for row_idx in range(inner_h):
            s_idx = start + row_idx
            if s_idx >= len(self.slots):
                break
            slot = self.slots[s_idx]
            is_sel = s_idx == self.selected_slot
            lock_icon = "[L]" if slot.locked else "   "
            label = f"{lock_icon} {slot.slot_key}: {slot.rendered_value}"

            attr = (
                curses.A_REVERSE | curses.A_BOLD
                if is_sel
                else (curses.color_pair(2) if slot.locked else 0)
            )
            self._safe_addstr(
                win, y + 1 + row_idx, x + 2, label.ljust(inner_w)[:inner_w], attr
            )

    def _draw_prompt_panel(self, win, y: int, x: int, h: int, w: int) -> None:
        wc = len(self.prompt_text.split())
        self._draw_box(win, y, x, h, w, f"LIVE PROMPT ({wc} words)", color_pair=2)
        inner_h = h - 2
        inner_w = w - 4
        if inner_h <= 0 or inner_w <= 8:
            return

        wrapped_prompt = textwrap.wrap(self.prompt_text, width=inner_w)
        row = y + 1
        max_row = y + h - 1

        highlight_phrase = (
            self.slots[self.selected_slot].rendered_value
            if self.slots and 0 <= self.selected_slot < len(self.slots)
            else ""
        )

        for line in wrapped_prompt:
            if row >= max_row:
                break
            if highlight_phrase and highlight_phrase in line:
                idx = line.index(highlight_phrase)
                before = line[:idx]
                match = line[idx : idx + len(highlight_phrase)]
                after = line[idx + len(highlight_phrase) :]
                self._safe_addstr(win, row, x + 2, before, curses.A_BOLD)
                self._safe_addstr(
                    win,
                    row,
                    x + 2 + len(before),
                    match,
                    curses.color_pair(4) | curses.A_BOLD,
                )
                self._safe_addstr(
                    win,
                    row,
                    x + 2 + len(before) + len(match),
                    after,
                    curses.A_BOLD,
                )
            else:
                self._safe_addstr(win, row, x + 2, line, curses.A_BOLD)
            row += 1

        if row + 2 < max_row:
            row += 1
            self._safe_addstr(win, row, x + 2, "─" * inner_w, curses.color_pair(3))
            row += 1
            self._safe_addstr(
                win,
                row,
                x + 2,
                "TEMPLATE STRUCTURE:",
                curses.color_pair(3) | curses.A_BOLD,
            )
            row += 1
            for t_line in textwrap.wrap(self.template, width=inner_w):
                if row >= max_row:
                    break
                self._safe_addstr(win, row, x + 2, t_line, curses.color_pair(3))
                row += 1

    def _draw_help_overlay(self, win, h: int, w: int) -> None:
        self._draw_box(
            win,
            2,
            2,
            h - 4,
            w - 4,
            "KEYBOARD SHORTCUTS (Press any key to close)",
            color_pair=4,
        )
        lines = [
            "Space / n      : Roll brand-new template & vocabulary (respects locked slots)",
            "r              : Keep current template structure, reroll all unlocked slots",
            "Up / Down / j/k: Navigate through filled vocabulary slots",
            "Enter          : Open interactive Slot Value Browser (filter & pick exact word)",
            "v              : Randomly reroll ONLY the currently highlighted slot",
            "l              : Lock or unlock the highlighted slot",
            "u              : Unlock all slots",
            "t / p          : Cycle next / previous Primary Theme",
            "T / P          : Cycle next / previous Secondary Theme (for blending)",
            "+ / -          : Adjust Primary vs. Secondary theme blend ratio (+/- 10%)",
            "/              : Search Primary Theme by keyword",
            "m              : Cycle length tier (SHORT -> MEDIUM -> LONG -> MAX)",
            "g              : Toggle --group-only (multi-person / crowd scenes)",
            "a              : Toggle --exclude-artists",
            "s              : Save prompt + metadata to favorites.jsonl & favorites.txt",
            "c              : Copy current prompt to system clipboard",
            "q / Esc        : Quit TUI",
        ]
        for i, line in enumerate(lines):
            if 4 + i >= h - 3:
                break
            self._safe_addstr(win, 4 + i, 4, line)

    def _handle_picker_key(self, key: int) -> None:
        if key == 27:  # Esc closes modal without changing slot
            self.picker_active = False
            self.status_msg = "Closed slot browser."
        elif key in (10, 13, curses.KEY_ENTER):
            self._commit_picker_choice()
        elif key == curses.KEY_UP:
            if self.picker_filtered:
                self.picker_cursor = (self.picker_cursor - 1) % len(
                    self.picker_filtered
                )
        elif key == curses.KEY_DOWN:
            if self.picker_filtered:
                self.picker_cursor = (self.picker_cursor + 1) % len(
                    self.picker_filtered
                )
        elif key == curses.KEY_PPAGE:  # Page Up
            if self.picker_filtered:
                self.picker_cursor = max(0, self.picker_cursor - 8)
        elif key == curses.KEY_NPAGE:  # Page Down
            if self.picker_filtered:
                self.picker_cursor = min(
                    len(self.picker_filtered) - 1, self.picker_cursor + 8
                )
        elif key in (curses.KEY_BACKSPACE, 127, 8):
            if self.picker_query:
                self.picker_query = self.picker_query[:-1]
                self._update_picker_filter()
        elif 32 <= key <= 126:
            self.picker_query += chr(key)
            self._update_picker_filter()

    def run(self, stdscr) -> None:
        curses.curs_set(0)
        if self.color_mode == "off":
            self.use_colors = False
        else:
            self.use_colors = curses.has_colors()

        if self.use_colors:
            curses.start_color()
            try:
                curses.use_default_colors()
                bg = -1
            except curses.error:
                bg = curses.COLOR_BLACK
            curses.init_pair(1, curses.COLOR_CYAN, bg)
            curses.init_pair(2, curses.COLOR_GREEN, bg)
            curses.init_pair(3, curses.COLOR_YELLOW, bg)
            curses.init_pair(4, curses.COLOR_BLACK, curses.COLOR_CYAN)
        else:
            # Monochrome fallback pairs
            for idx in range(1, 5):
                curses.init_pair(idx, curses.COLOR_WHITE, curses.COLOR_BLACK)

        while True:
            self.draw(stdscr)
            key = stdscr.getch()

            if self.show_help:
                self.show_help = False
                continue

            if key == curses.KEY_RESIZE:
                self.status_msg = "Layout adapted to new terminal dimensions."
                continue

            if self.picker_active:
                self._handle_picker_key(key)
                continue

            if key in (ord("q"), ord("Q"), 27):
                break
            elif key in (ord("?"), ord("h"), ord("H")):
                self.show_help = True
            elif key in (ord(" "), ord("n"), ord("N")):
                self.roll_all()
                self.status_msg = "Generated new template & prompt."
            elif key in (ord("r"), ord("R")):
                self.reroll_unlocked_slots()
                self.status_msg = "Rerolled unlocked vocabulary slots."
            elif key in (curses.KEY_UP, ord("k")):
                if self.slots:
                    self.selected_slot = (self.selected_slot - 1) % len(self.slots)
            elif key in (curses.KEY_DOWN, ord("j")):
                if self.slots:
                    self.selected_slot = (self.selected_slot + 1) % len(self.slots)
            elif key in (10, 13, curses.KEY_ENTER):
                self.open_slot_picker()
            elif key in (ord("v"), ord("V")):
                self.reroll_single_slot()
            elif key in (ord("l"), ord("L")):
                self.toggle_slot_lock()
            elif key in (ord("u"), ord("U")):
                for s in self.slots:
                    s.locked = False
                self.status_msg = "Unlocked all slots."
            elif key == ord("t"):
                self.primary_idx = (self.primary_idx + 1) % len(self.theme_names)
                self.roll_all()
            elif key == ord("p"):
                self.primary_idx = (self.primary_idx - 1) % len(self.theme_names)
                self.roll_all()
            elif key == ord("T"):
                self.secondary_idx = (self.secondary_idx + 1) % len(self.theme_names)
                self.roll_all()
            elif key == ord("P"):
                self.secondary_idx = (self.secondary_idx - 1) % len(self.theme_names)
                self.roll_all()
            elif key in (ord("+"), ord("=")):
                self.primary_ratio = min(0.95, round(self.primary_ratio + 0.10, 2))
                self.reroll_unlocked_slots()
                self.status_msg = (
                    f"Updated blend ratio: {self.primary_ratio:.0%} / {1 - self.primary_ratio:.0%}"
                )
            elif key in (ord("-"), ord("_")):
                self.primary_ratio = max(0.05, round(self.primary_ratio - 0.10, 2))
                self.reroll_unlocked_slots()
                self.status_msg = (
                    f"Updated blend ratio: {self.primary_ratio:.0%} / {1 - self.primary_ratio:.0%}"
                )
            elif key == ord("/"):
                self.search_theme(stdscr, is_secondary=False)
            elif key in (ord("m"), ord("M")):
                self.length_idx = (self.length_idx + 1) % len(self.LENGTHS)
                self.roll_all()
                self.status_msg = (
                    f"Length tier set to {self.LENGTHS[self.length_idx].upper()}."
                )
            elif key in (ord("g"), ord("G")):
                self.group_only = not self.group_only
                self.roll_all()
                self.status_msg = (
                    f"Group-Only mode: {'ON' if self.group_only else 'OFF'}"
                )
            elif key in (ord("a"), ord("A")):
                self.exclude_artists = not self.exclude_artists
                self.roll_all()
                self.status_msg = (
                    f"Exclude Artists: {'ON' if self.exclude_artists else 'OFF'}"
                )
            elif key in (ord("s"), ord("S")):
                self.save_favorite()
            elif key in (ord("c"), ord("C")):
                self.copy_to_clipboard()


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Responsive TUI Playground for PromptBuilder."
    )
    parser.add_argument(
        "--theme",
        type=str,
        default="random",
        help="Initial primary theme name (default: random).",
    )
    parser.add_argument(
        "--secondary-theme",
        type=str,
        default="none",
        help="Initial secondary theme name for 2-theme blending (default: none).",
    )
    parser.add_argument(
        "--ratio",
        type=float,
        default=0.70,
        help="Initial primary theme blend ratio from 0.05 to 0.95 (default: 0.70).",
    )
    parser.add_argument(
        "--length",
        choices=["simple", "short", "medium", "long", "max"],
        default="long",
        help="Initial prompt length tier (default: long).",
    )
    parser.add_argument(
        "--group-only",
        action="store_true",
        help="Start with multi-person / ensemble templates enabled.",
    )
    parser.add_argument(
        "--exclude",
        type=str,
        default=None,
        help="Comma-separated vocabulary tags to exclude globally (e.g. 'scifi,horror,neon').",
    )
    parser.add_argument(
        "--exclude-artists",
        action="store_true",
        help="Start with artist-referencing templates disabled.",
    )
    parser.add_argument(
        "--tag-balance",
        type=float,
        default=0.55,
        help="IDF rarity balancing strength from 0.0 to 1.0 (default: 0.55).",
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=None,
        help="Fixed random seed for reproducible initial rolls.",
    )
    parser.add_argument(
        "--template",
        type=str,
        default=None,
        help="Start with a locked raw template string.",
    )
    parser.add_argument(
        "--favorites",
        type=str,
        default="favorites",
        help="Base filename for saved favorites (.txt and .jsonl, default: favorites).",
    )
    parser.add_argument(
        "--color",
        choices=["auto", "on", "off"],
        default="auto",
        help="Terminal color mode: auto (default), on, or off (monochrome).",
    )
    parser.add_argument(
        "--clip",
        action="store_true",
        help="Automatically copy every rolled or saved prompt to the system clipboard.",
    )
    parser.add_argument("--grammar", type=str, default="grammar.json")
    parser.add_argument("--vocab", type=str, default="vocab.json")
    parser.add_argument("--themes", type=str, default="themes.json")
    args = parser.parse_args()

    extra_excludes = (
        {t.strip().lower() for t in args.exclude.split(",") if t.strip()}
        if args.exclude
        else set()
    )

    tui = PromptTUI(
        grammar_path=args.grammar,
        vocab_path=args.vocab,
        themes_path=args.themes,
        color_mode=args.color,
        auto_clip=args.clip,
        initial_theme=args.theme,
        secondary_theme=args.secondary_theme,
        blend_ratio=args.ratio,
        initial_length=args.length,
        group_only=args.group_only,
        exclude_artists=args.exclude_artists,
        extra_exclude_tags=extra_excludes,
        seed=args.seed,
        tag_balance=args.tag_balance,
        initial_template=args.template,
        favorites_base=args.favorites,
    )
    curses.wrapper(tui.run)


if __name__ == "__main__":
    main()
