import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";

type Variant = "primary" | "secondary" | "ghost" | "danger";
type Size = "sm" | "md" | "lg";

const variants: Record<Variant, string> = {
  primary: "bg-accent text-on-accent hover:bg-accent-hover",
  secondary: "bg-surface-3 text-text border border-border-input hover:bg-surface-2",
  ghost: "bg-transparent text-text hover:bg-surface-3",
  danger: "bg-danger text-on-danger hover:brightness-110",
};
const sizes: Record<Size, string> = {
  sm: "h-6 px-2 text-xs gap-1",
  md: "h-8 px-3 text-sm gap-1.5",
  lg: "h-10 px-4 text-base gap-2",
};

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  loading?: boolean;
  icon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", loading = false, icon, children, className = "", disabled, ...rest },
  ref,
) {
  return (
    <button
      ref={ref}
      type="button"
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      className={`anim inline-flex shrink-0 items-center justify-center rounded-sm font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${variants[variant]} ${sizes[size]} ${className}`}
      {...rest}
    >
      {loading ? <span aria-hidden className="size-3 animate-spin rounded-pill border-2 border-current border-t-transparent" data-anim /> : icon}
      {children}
    </button>
  );
});

export interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string; // obligatoire : seul nom accessible d'un bouton sans texte
  icon: ReactNode;
  size?: Size;
  variant?: Variant;
}

export function IconButton({ label, icon, size = "md", variant = "ghost", className = "", ...rest }: IconButtonProps) {
  const box = size === "sm" ? "size-6" : size === "md" ? "size-8" : "size-10";
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`anim inline-flex items-center justify-center rounded-sm transition-colors disabled:opacity-45 ${variants[variant]} ${box} ${className}`}
      {...rest}
    >
      {icon}
    </button>
  );
}

/** Bouton à deux états (aria-pressed) : mute, REC, superposition… L'état change instantanément. */
export function Toggle({
  pressed,
  onPressedChange,
  tone = "accent",
  children,
  className = "",
  ...rest
}: Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onChange"> & {
  pressed: boolean;
  onPressedChange: (next: boolean) => void;
  tone?: "accent" | "danger" | "warning" | "success";
}) {
  const on = {
    accent: "bg-accent text-on-accent border-accent",
    danger: "bg-danger text-on-danger border-danger",
    warning: "bg-warning text-on-warning border-warning",
    success: "bg-success text-on-success border-success",
  }[tone];
  return (
    <button
      type="button"
      aria-pressed={pressed}
      onClick={() => onPressedChange(!pressed)}
      className={`inline-flex h-8 min-w-8 items-center justify-center gap-1.5 rounded-sm border px-2 text-xs font-semibold tracking-wide uppercase ${
        pressed ? on : "border-border-input bg-surface-3 text-text-muted hover:text-text"
      } ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}
