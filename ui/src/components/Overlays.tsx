import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import * as Dropdown from "@radix-ui/react-dropdown-menu";
import * as Ctx from "@radix-ui/react-context-menu";
import * as RTabs from "@radix-ui/react-tabs";
import { Button } from "./Button";

const menuPanel = "min-w-44 rounded-md border border-border bg-surface-2 p-1 shadow-pop";
const menuItem =
  "flex h-7 cursor-default items-center gap-2 rounded-xs px-2 text-sm text-text outline-none data-[highlighted]:bg-surface-3 data-[disabled]:opacity-45 data-[danger]:text-danger";

export interface MenuEntry {
  label: string;
  onSelect?: () => void;
  danger?: boolean;
  disabled?: boolean;
  shortcut?: string;
  separator?: boolean;
}

function Entries({ items, Item, Sep }: { items: MenuEntry[]; Item: typeof Dropdown.Item; Sep: typeof Dropdown.Separator }) {
  return (
    <>
      {items.map((it, i) =>
        it.separator ? (
          <Sep key={i} className="my-1 h-px bg-border" />
        ) : (
          <Item key={i} className={menuItem} disabled={it.disabled} data-danger={it.danger || undefined} onSelect={it.onSelect}>
            <span className="flex-1">{it.label}</span>
            {it.shortcut && <span className="tabular text-xs text-text-muted">{it.shortcut}</span>}
          </Item>
        ),
      )}
    </>
  );
}

export function Menu({ trigger, items }: { trigger: ReactNode; items: MenuEntry[] }) {
  return (
    <Dropdown.Root>
      <Dropdown.Trigger asChild>{trigger}</Dropdown.Trigger>
      <Dropdown.Portal>
        <Dropdown.Content className={menuPanel} sideOffset={4}>
          <Entries items={items} Item={Dropdown.Item} Sep={Dropdown.Separator} />
        </Dropdown.Content>
      </Dropdown.Portal>
    </Dropdown.Root>
  );
}

/** Menu contextuel (clic droit, ou Maj+F10 / touche Menu au clavier). */
export function ContextMenu({ children, items }: { children: ReactNode; items: MenuEntry[] }) {
  return (
    <Ctx.Root>
      <Ctx.Trigger asChild>{children}</Ctx.Trigger>
      <Ctx.Portal>
        <Ctx.Content className={menuPanel}>
          <Entries items={items} Item={Ctx.Item as typeof Dropdown.Item} Sep={Ctx.Separator as typeof Dropdown.Separator} />
        </Ctx.Content>
      </Ctx.Portal>
    </Ctx.Root>
  );
}

/** Confirmation d'une action lourde (couper la sortie DMX, effacer…). Focus initial sur Annuler. */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel,
  onConfirm,
  onCancel,
  cancelLabel = "Annuler",
  danger = true,
}: {
  onCancel?: () => void;
  cancelLabel?: string;
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  description: string;
  confirmLabel: string;
  onConfirm: () => void;
  danger?: boolean;
}) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-50 bg-black/60" />
        <AlertDialog.Content className="fixed top-1/2 left-1/2 z-50 w-[420px] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-border bg-surface-2 p-5 shadow-pop">
          <AlertDialog.Title className="text-lg font-semibold">{title}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-sm text-text-muted">{description}</AlertDialog.Description>
          <div className="mt-5 flex justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button autoFocus onClick={onCancel}>{cancelLabel}</Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action asChild>
              <Button variant={danger ? "danger" : "primary"} onClick={onConfirm}>
                {confirmLabel}
              </Button>
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** Dialogue de saisie (éditeur, assistant). Échap ou « Fermer » abandonne ; le contenu fournit ses boutons. */
export function FormDialog({
  open,
  onOpenChange,
  title,
  description,
  width = 720,
  children,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  description?: string;
  width?: number;
  children: ReactNode;
}) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-50 bg-black/60" />
        <AlertDialog.Content
          style={{ width }}
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[90vh] max-w-[95vw] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-lg border border-border bg-surface-2 p-5 shadow-pop"
        >
          <div className="flex items-start justify-between gap-3">
            <div>
              <AlertDialog.Title className="text-lg font-semibold">{title}</AlertDialog.Title>
              <AlertDialog.Description className={description ? "mt-1 text-sm text-text-muted" : "sr-only"}>{description ?? title}</AlertDialog.Description>
            </div>
            <AlertDialog.Cancel asChild>
              <Button size="sm" variant="ghost">Fermer</Button>
            </AlertDialog.Cancel>
          </div>
          <div className="min-h-0 overflow-auto">{children}</div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

export function Tabs({ tabs, label, initial }: { tabs: { id: string; label: string; content: ReactNode }[]; label: string; initial?: string }) {
  return (
    <RTabs.Root defaultValue={initial ?? tabs[0]?.id} className="flex flex-col">
      <RTabs.List aria-label={label} className="flex gap-1 border-b border-border">
        {tabs.map((t) => (
          <RTabs.Trigger
            key={t.id}
            value={t.id}
            className="-mb-px h-8 border-b-2 border-transparent px-3 text-xs font-semibold tracking-wide text-text-muted uppercase hover:text-text data-[state=active]:border-accent data-[state=active]:text-text"
          >
            {t.label}
          </RTabs.Trigger>
        ))}
      </RTabs.List>
      {tabs.map((t) => (
        <RTabs.Content key={t.id} value={t.id} className="pt-3">
          {t.content}
        </RTabs.Content>
      ))}
    </RTabs.Root>
  );
}

/* ---------- Toasts : annonces polies, erreurs assertives ---------- */
type Tone = "info" | "success" | "warning" | "error";
interface Toast {
  id: number;
  tone: Tone;
  text: string;
}
const ToastCtx = createContext<(tone: Tone, text: string) => void>(() => {});
export const useToast = () => useContext(ToastCtx);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [list, setList] = useState<Toast[]>([]);
  const push = useCallback((tone: Tone, text: string) => {
    const id = Date.now() + Math.random();
    setList((l) => [...l.slice(-3), { id, tone, text }]);
    // les erreurs restent jusqu'à fermeture : une panne matérielle ne doit pas disparaître seule
    if (tone !== "error") setTimeout(() => setList((l) => l.filter((t) => t.id !== id)), 3500);
  }, []);
  const border = { info: "border-accent", success: "border-success", warning: "border-warning", error: "border-danger" };
  return (
    <ToastCtx.Provider value={push}>
      {children}
      <div className="pointer-events-none fixed right-3 bottom-9 flex w-80 flex-col gap-2">
        <div aria-live="polite" className="contents">
          {list.filter((t) => t.tone !== "error").map((t) => (
            <div key={t.id} className={`pointer-events-auto rounded-md border-l-4 bg-surface-2 px-3 py-2 text-sm shadow-pop ${border[t.tone]}`}>
              {t.text}
            </div>
          ))}
        </div>
        <div role="alert" className="contents">
          {list.filter((t) => t.tone === "error").map((t) => (
            <div key={t.id} className={`pointer-events-auto flex items-start gap-2 rounded-md border-l-4 bg-surface-2 px-3 py-2 text-sm shadow-pop ${border.error}`}>
              <span className="flex-1">{t.text}</span>
              <button className="text-xs text-text-muted underline" onClick={() => setList((l) => l.filter((x) => x.id !== t.id))}>
                Fermer
              </button>
            </div>
          ))}
        </div>
      </div>
    </ToastCtx.Provider>
  );
}
