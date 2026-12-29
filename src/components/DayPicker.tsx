import { useEffect, useMemo, useRef, useState } from "react";
import { DayPicker as RdpDayPicker } from "react-day-picker";
import "react-day-picker/style.css";
import { copy } from "../copy";
import { dateToIso, isoToDate } from "../lib/day";

type Props = {
  value: string;
  today: string;
  label: string;
  markedDays: string[];
  onSelect: (day: string) => void;
  onToday: () => void;
};

export function DayPicker({ value, today, label, markedDays, onSelect, onToday }: Props) {
  const [open, setOpen] = useState(false);
  const [month, setMonth] = useState(() => isoToDate(value));
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (open) setMonth(isoToDate(value));
  }, [open, value]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      setOpen(false);
      buttonRef.current?.focus();
    };
    const onPointer = (event: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    const onFocus = (event: FocusEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onPointer);
    document.addEventListener("focusin", onFocus);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", onPointer);
      document.removeEventListener("focusin", onFocus);
    };
  }, [open]);

  function closeAndFocusButton() {
    setOpen(false);
    buttonRef.current?.focus();
  }

  const marked = useMemo(() => markedDays.map(isoToDate), [markedDays]);

  return (
    <div className="label day-picker" ref={rootRef}>
      <button
        ref={buttonRef}
        type="button"
        className="date-btn"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen((current) => !current)}
      >
        {label}
      </button>
      {open ? (
        <div className="day-picker-pop" role="dialog" aria-label={copy.chooseDay}>
          <RdpDayPicker
            mode="single"
            required
            selected={isoToDate(value)}
            month={month}
            onMonthChange={setMonth}
            onSelect={(date) => {
              if (!date) return;
              closeAndFocusButton();
              onSelect(dateToIso(date));
            }}
            today={isoToDate(today)}
            modifiers={{ hasContent: marked }}
            modifiersClassNames={{ hasContent: "has-content" }}
            showOutsideDays
            autoFocus
            aria-label={copy.chooseDay}
          />
          <div className="day-picker-foot">
            <button
              type="button"
              className="btn ghost"
              onClick={() => {
                closeAndFocusButton();
                onToday();
              }}
            >
              {copy.todayButton}
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
