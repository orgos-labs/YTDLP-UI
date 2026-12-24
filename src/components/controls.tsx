import { ChevronRight } from "lucide-react";
import { type ReactNode, useId } from "react";

export function Toggle({ on, onChange, id, describedBy, disabled }: { on: boolean; onChange: (on: boolean) => void; id: string; describedBy?: string; disabled?: boolean }) {
  return (
    <label className="relative inline-flex flex-none">
      <input id={id} type="checkbox" role="switch" checked={on} disabled={disabled} aria-describedby={describedBy} onChange={(e) => onChange(e.target.checked)} className="peer sr-only" />
      <span aria-hidden className={`flex h-[22px] w-10 items-center rounded-full border p-[3px] transition-colors peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-accent ${on ? "justify-end border-accent bg-accent" : "border-soft"}`}>
        <span className={`size-3.5 rounded-full ${on ? "bg-on-accent" : "bg-soft"}`} />
      </span>
    </label>
  );
}

/** Two or three choices side by side. */
export function Segments<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: readonly (readonly [T, string])[]; onChange: (value: T) => void }) {
  const name = useId();
  return (
    <fieldset className="flex h-10 flex-none rounded-lg bg-well p-1">
      <legend className="sr-only">{label}</legend>
      {options.map(([id, text]) => (
        <label key={id} className={`flex items-center rounded-md px-4 has-focus-visible:outline-2 has-focus-visible:outline-offset-1 has-focus-visible:outline-accent ${value === id ? "bg-panel font-semibold shadow-sm" : "text-soft hover:text-ink"}`}>
          <input type="radio" name={name} checked={value === id} onChange={() => onChange(id)} className="sr-only" />
          {text}
        </label>
      ))}
    </fieldset>
  );
}

/** A section that starts closed. */
export function More({ title, note, children, open }: { title: string; note?: ReactNode; children: ReactNode; open?: boolean }) {
  return (
    <details open={open}>
      <summary className="flex items-center gap-2 rounded-md py-3 hover:text-ink">
        <ChevronRight size={16} className="chevron flex-none text-soft" />
        <span className="font-semibold">{title}</span>
        {note && <span className="text-[13px] text-soft">{note}</span>}
      </summary>
      {children}
    </details>
  );
}

export function Thumb({ src, className, children }: { src: string | null; className: string; children?: ReactNode }) {
  return (
    <div className={`relative grid flex-none place-items-center overflow-hidden rounded-md bg-well text-soft ${className}`}>
      {children}
      {src && <img src={src} alt="" loading="lazy" referrerPolicy="no-referrer" className="absolute inset-0 size-full object-cover" onError={(e) => { e.currentTarget.hidden = true; }} />}
    </div>
  );
}
