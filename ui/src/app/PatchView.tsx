import { useEffect, useMemo, useState } from "react";
import { Copy, Download, FileUp, Pencil, Plus, Redo2, Trash2, TriangleAlert, Undo2, Upload } from "lucide-react";
import { Button, IconButton, Toggle } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import { FormDialog } from "../components/Overlays";
import type { EngineLink } from "../engine/link";
import type { Fixture, FixtureSettings, PatchView as PV, Profile, Snapshot, WizardRow } from "../engine/types";
import { globalShortcutsAllowed } from "../lib/shortcuts";
import { moverIds } from "./FxPanel";
import { Plan2D, type Move } from "./Plan2D";
import { ProfileEditor } from "./ProfileEditor";

type SortKey = "order" | "name" | "model" | "address";
const NEW_PROFILE: Profile = {
  id: "", manufacturer: "", model: "", kind: "par", source: "user", source_license: null,
  modes: [{ name: "3 canaux", channels: [{ attr: "red", name: "Rouge", default: 0 }, { attr: "green", name: "Vert", default: 0 }, { attr: "blue", name: "Bleu", default: 0 }] }],
};

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const SOURCE: Record<string, string> = { user: "Luma", qlcplus: "QLC+", ofl: "Open Fixture Library", gdtf: "GDTF", ma_xml: "grandMA" };

/** Patch (S09 + S11) : bibliothèque, ajout, adresses, groupes A–H, multi-sélection, annuler/rétablir, réglages lyre. */
export function PatchView({ link, view, setView, snap, run }: { link: EngineLink; view: PV; setView: (v: PV) => void; snap: Snapshot | null; run: Run }) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [search, setSearch] = useState("");
  const [maker, setMaker] = useState("");
  const [profileId, setProfileId] = useState("generic-rgb");
  const [modeName, setModeName] = useState("");
  const [count, setCount] = useState(4);
  const [universe, setUniverse] = useState("1");
  const [autoAddr, setAutoAddr] = useState(true);
  const [address, setAddress] = useState(1);
  const [group, setGroup] = useState("grp-A");
  const [name, setName] = useState("");
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: "order", desc: false });
  const [editing, setEditing] = useState<Profile | null>(null);
  const [wizard, setWizard] = useState<WizardRow[] | null>(null);

  useEffect(() => {
    void link.profiles().then(setProfiles);
  }, [link]);

  const { patch, overlaps } = view;
  const overlapIds = new Set(overlaps.flat());
  const makers = useMemo(() => [...new Set(profiles.map((p) => p.manufacturer))].sort((a, b) => a.localeCompare(b, "fr")), [profiles]);
  const q = search.trim().toLowerCase();
  const found = profiles.filter((p) => (!maker || p.manufacturer === maker) && (!q || `${p.manufacturer} ${p.model}`.toLowerCase().includes(q)));
  const profile = profiles.find((p) => p.id === profileId);
  const mode = profile?.modes.find((m) => m.name === modeName) ?? profile?.modes[0];
  const footprint = mode?.channels.length ?? 0;
  const movers = new Set(moverIds(patch));
  const groupsOf = (id: string) => patch.groups.filter((g) => g.members.includes(id)).map((g) => g.id);
  const fq = filter.trim().toLowerCase();
  const modelOf = (f: Fixture) => patch.profiles.find((p) => p.id === f.profile_id)?.model ?? "";
  const shown = patch.fixtures
    .filter((f) => !fq || `${f.name} ${modelOf(f)}`.toLowerCase().includes(fq))
    .sort((a, b) => {
      const c =
        sort.key === "name" ? a.name.localeCompare(b.name, "fr", { numeric: true })
        : sort.key === "model" ? modelOf(a).localeCompare(modelOf(b), "fr") || a.patch_order - b.patch_order
        : sort.key === "address" ? a.universe - b.universe || a.address - b.address
        : a.patch_order - b.patch_order;
      return sort.desc ? -c : c;
    });
  const sortBy = (key: SortKey) => setSort((s) => ({ key, desc: s.key === key && !s.desc }));
  const ariaSort = (key: SortKey) => (sort.key === key ? (sort.desc ? "descending" : "ascending") : "none");
  const th = (k: SortKey, text: string) => (
    <th className="px-2 py-2 font-semibold" aria-sort={ariaSort(k)}>
      <button type="button" onClick={() => sortBy(k)} className="uppercase hover:text-text">
        {text} <span aria-hidden>{sort.key === k ? (sort.desc ? "▼" : "▲") : ""}</span>
      </button>
    </th>
  );
  const sel = patch.fixtures.filter((f) => selected.includes(f.id));
  const move = async (moves: Move[]) => {
    if (moves.length) apply(await run(link.patchMove(moves)));
  };
  /** Aligner (même x ou même y) ou répartir à intervalles réguliers entre les extrêmes. */
  const arrange = (axis: "x" | "y", mode: "align" | "spread") => {
    const k = axis === "x" ? "pos2d_x" : "pos2d_y";
    const vals = sel.map((f) => f[k]);
    const sorted = [...sel].sort((a, b) => a[k] - b[k]);
    const lo = Math.min(...vals), hi = Math.max(...vals), mean = vals.reduce((s, v) => s + v, 0) / vals.length;
    void move(
      sorted.map((f, i) => {
        const v = mode === "align" ? mean : lo + ((hi - lo) * i) / Math.max(1, sorted.length - 1);
        return axis === "x" ? [f.id, v, f.pos2d_y] : [f.id, f.pos2d_x, v];
      }),
    );
  };
  const saveProfile = async (p: Profile) => {
    const saved = await run(link.profileSave(p), "Profil enregistré dans « Mes projecteurs »");
    if (!saved) return;
    setEditing(null);
    setProfiles(await link.profiles());
    setMaker("");
    setSearch("");
    setProfileId(saved.id);
    setModeName(saved.modes[0].name);
  };
  const one = selected.length === 1 ? patch.fixtures.find((f) => f.id === selected[0]) : undefined;

  const apply = (v: PV | undefined) => {
    if (!v) return;
    setView(v);
    setSelected((s) => s.filter((id) => v.patch.fixtures.some((f) => f.id === id)));
  };
  const update = async (f: Fixture) => {
    const v = await run(link.patchUpdate(f));
    if (v) setView(v);
    else setView({ ...view }); // erreur : on réaffiche les valeurs du show
  };
  const undo = async () => {
    if (view.can_undo) apply(await run(link.patchUndo(), "Modification annulée"));
  };
  const redo = async () => {
    if (view.can_redo) apply(await run(link.patchRedo(), "Modification rétablie"));
  };

  // Ctrl+Z / Ctrl+Y (ou Ctrl+Maj+Z) : hors des champs de saisie, qui gardent leur propre annulation.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || !globalShortcutsAllowed(e.target)) return;
      const k = e.key.toLowerCase();
      if (k === "z" && !e.shiftKey) (e.preventDefault(), void undo());
      else if (k === "y" || (k === "z" && e.shiftKey)) (e.preventDefault(), void redo());
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const add = async () => {
    apply(
      await run(
        link.patchAdd({
          profile_id: profileId,
          mode_name: mode?.name ?? null,
          count,
          universe: Number(universe),
          address: autoAddr ? null : address,
          group_id: group || null,
          name: name.trim() || null,
        }),
        `${count} projecteur${count > 1 ? "s" : ""} ajouté${count > 1 ? "s" : ""}`,
      ),
    );
  };

  const importQxf = async () => {
    const path = await link.pickFile("qxf");
    if (!path) return;
    const p = await run(link.importQxf(path), "Profil importé dans « Mes projecteurs »");
    if (!p) return;
    setProfiles(await link.profiles());
    setMaker("");
    setSearch("");
    setProfileId(p.id);
    setModeName(p.modes[0].name);
  };

  const setSettings = (f: Fixture, s: Partial<FixtureSettings>) => void update({ ...f, settings: { ...f.settings, ...s } });

  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(0,1fr)_340px] gap-1">
      <section aria-label="Patch" className="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3">
        <form
          className="flex flex-wrap items-end gap-2 rounded-md bg-surface-2 p-3"
          onSubmit={(e) => {
            e.preventDefault();
            void add();
          }}
        >
          <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
            Rechercher
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="fabricant ou modèle"
              className="h-8 w-36 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
            />
          </label>
          <Select label="Fabricant" value={maker} onChange={setMaker} options={[{ value: "", label: "Tous" }, ...makers.map((m) => ({ value: m, label: m }))]} />
          <Select
            label={`Modèle (${found.length})`}
            value={found.some((p) => p.id === profileId) ? profileId : ""}
            onChange={(id) => {
              setProfileId(id);
              setModeName("");
            }}
            options={[
              ...(found.some((p) => p.id === profileId) ? [] : [{ value: "", label: found.length ? "Choisir…" : "Aucun résultat" }]),
              ...found.map((p) => ({ value: p.id, label: `${p.manufacturer === "Générique" ? "" : `${p.manufacturer} · `}${p.model}` })),
            ]}
          />
          {profile && profile.modes.length > 1 && (
            <Select label="Mode" value={mode?.name ?? ""} onChange={setModeName} options={profile.modes.map((m) => ({ value: m.name, label: `${m.name} (${m.channels.length} can.)` }))} />
          )}
          <NumberField label="Nombre" value={count} onChange={setCount} min={1} max={64} />
          <Select label="Univers" value={universe} onChange={setUniverse} options={[1, 2, 3, 4].map((u) => ({ value: String(u), label: `Univers ${u}` }))} />
          <div className="flex flex-col gap-1">
            <label className="inline-flex items-center gap-1.5 text-xs text-text-muted">
              <input type="checkbox" checked={autoAddr} onChange={(e) => setAutoAddr(e.target.checked)} className="size-4 accent-[var(--luma-accent)]" />
              Adresse auto
            </label>
            {!autoAddr && (
              <NumberField
                label="Adresse de départ"
                value={address}
                onChange={setAddress}
                min={1}
                max={512}
                invalid={address + footprint * count - 1 > 512 ? `Dépasse 512 (${address + footprint * count - 1})` : undefined}
              />
            )}
          </div>
          <Select label="Groupe" value={group} onChange={setGroup} options={[{ value: "", label: "Aucun" }, ...patch.groups.map((g) => ({ value: g.id, label: `${g.code} · ${g.name}` }))]} />
          <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
            Nom (facultatif)
            <input value={name} onChange={(e) => setName(e.target.value)} maxLength={60} placeholder={profile?.model} className="h-8 w-32 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text" />
          </label>
          <Button type="submit" variant="primary" icon={<Plus size={16} />} disabled={!profile}>
            Ajouter
          </Button>
          <Button type="button" variant="ghost" icon={<FileUp size={14} />} onClick={() => void importQxf()} title="Ajoute une définition QLC+ (.qxf) à « Mes projecteurs »">
            Importer .qxf
          </Button>
          <Button type="button" variant="ghost" icon={<Plus size={14} />} onClick={() => setEditing(structuredClone(NEW_PROFILE))}>
            Nouveau profil
          </Button>
          {profile && (
            <Button
              type="button"
              variant="ghost"
              icon={<Pencil size={14} />}
              title={profile.source === "user" && profile.id.startsWith("user-") ? undefined : "Crée une copie modifiable dans « Mes projecteurs »"}
              onClick={() =>
                setEditing(profile.id.startsWith("user-") ? structuredClone(profile) : { ...structuredClone(profile), id: "", source: "user", source_license: null, model: `${profile.model} (copie)` })
              }
            >
              {profile.id.startsWith("user-") ? "Modifier le profil" : "Copier le profil"}
            </Button>
          )}
          {profile && !profile.id.startsWith("generic-") && (
            <IconButton
              label={`Retirer ${profile.model} de « Mes projecteurs »`}
              icon={<Trash2 size={14} />}
              onClick={async () => {
                if (!confirm(`Retirer « ${profile.model} » de « Mes projecteurs » ? Les shows qui l'utilisent gardent leur copie.`)) return;
                if ((await run(link.profileDelete(profile.id), "Profil retiré")) === undefined) return;
                setProfiles(await link.profiles());
                setProfileId("generic-rgb");
                setModeName("");
              }}
            />
          )}
          {profile && (
            <p className="w-full truncate text-xs text-text-muted" title={mode?.channels.map((c) => c.name).join(", ")}>
              Source : {SOURCE[profile.source] ?? profile.source}
              {profile.source_license ? ` (${profile.source_license})` : ""} · {footprint} canaux : {mode?.channels.map((c) => c.name).join(", ")}
            </p>
          )}
        </form>

        <div className="flex flex-wrap items-center gap-1">
          <IconButton label="Annuler (Ctrl+Z)" icon={<Undo2 size={16} />} disabled={!view.can_undo} onClick={() => void undo()} />
          <IconButton label="Rétablir (Ctrl+Y)" icon={<Redo2 size={16} />} disabled={!view.can_redo} onClick={() => void redo()} />
          <input
            type="search"
            aria-label="Filtrer la liste des projecteurs"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Filtrer…"
            className="h-8 w-32 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
          />
          {selected.length > 0 && (
            <span className="inline-flex items-center gap-1 border-l border-border pl-2" role="group" aria-label="Actions sur la sélection">
              <span className="text-xs text-text-muted">{selected.length} sélectionné{selected.length > 1 ? "s" : ""}</span>
              <Button size="sm" variant="ghost" icon={<Copy size={14} />} onClick={async () => apply(await run(link.patchDuplicate(selected), "Projecteurs dupliqués"))}>
                Dupliquer
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={async () => {
                  const base = prompt("Nom de base (numéroté 1, 2, 3…)", "Projecteur");
                  if (base?.trim()) apply(await run(link.patchRename(selected, base)));
                }}
              >
                Renommer
              </Button>
              <Button
                size="sm"
                variant="danger"
                icon={<Trash2 size={14} />}
                onClick={async () => {
                  if (!confirm(`Retirer ${selected.length} projecteur${selected.length > 1 ? "s" : ""} du patch ? (Ctrl+Z pour annuler)`)) return;
                  apply(await run(link.patchDelete(selected), "Projecteurs retirés"));
                }}
              >
                Retirer
              </Button>
            </span>
          )}
          <span className="ml-auto inline-flex gap-1">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setWizard(patch.groups.map((g) => ({ group_id: g.id, profile_id: g.code === "G" ? "generic-mover" : "generic-drgb", mode_name: null, count: 0 })))}
            >
              Assistant…
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={async () => {
                if (patch.fixtures.length && !confirm("Remplacer tous les projecteurs par le patch de démonstration ? (Ctrl+Z pour annuler)")) return;
                apply(await run(link.patchDemo(), "Patch de démonstration chargé"));
              }}
            >
              Démo
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={patch.fixtures.length === 0}
              onClick={async () => {
                const path = await link.pickExportPath("csv", "patch");
                if (path) await run(link.patchExportCsv(path), "Liste exportée en CSV");
              }}
            >
              CSV
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<Upload size={14} />}
              onClick={async () => {
                const path = await link.pickFile("lumapatch");
                if (path && confirm("Remplacer le patch actuel par celui du fichier ? (Ctrl+Z pour annuler)")) apply(await run(link.patchImport(path), "Patch importé"));
              }}
            >
              Importer
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<Download size={14} />}
              disabled={patch.fixtures.length === 0}
              onClick={async () => {
                const path = await link.pickExportPath("lumapatch", "patch");
                if (path) await run(link.patchExport(path), "Patch exporté");
              }}
            >
              Exporter
            </Button>
          </span>
        </div>

        {overlaps.length > 0 && (
          <p role="status" className="flex items-center gap-2 rounded-sm border border-warning/60 px-3 py-2 text-sm text-warning">
            <TriangleAlert size={16} aria-hidden />
            {overlaps.length} chevauchement{overlaps.length > 1 ? "s" : ""} d'adresses : deux projecteurs différents partagent des canaux.
          </p>
        )}

        <div className="min-h-0 flex-1 overflow-auto rounded-md border border-border">
          {patch.fixtures.length === 0 ? (
            <div className="flex h-full min-h-40 flex-col items-center justify-center gap-1 p-6 text-center">
              <p className="text-lg font-semibold">Aucun projecteur</p>
              <p className="text-sm text-text-muted">Choisissez un modèle et un groupe ci-dessus, puis « Ajouter ».</p>
            </div>
          ) : (
            <table className="w-full border-collapse text-sm">
              <thead className="sticky top-0 z-10 bg-surface-2 text-left text-xs text-text-muted uppercase">
                <tr>
                  <th className="w-8 px-2 py-2">
                    <input
                      type="checkbox"
                      aria-label="Tout sélectionner"
                      checked={shown.length > 0 && shown.every((f) => selected.includes(f.id))}
                      onChange={(e) => setSelected(e.target.checked ? shown.map((f) => f.id) : [])}
                      className="size-4 accent-[var(--luma-accent)]"
                    />
                  </th>
                  {th("name", "Nom")}
                  {th("model", "Modèle")}
                  <th className="px-2 py-2 font-semibold">Univers</th>
                  {th("address", "Adresse")}
                  <th className="px-2 py-2 font-semibold">Groupes</th>
                  <th className="px-2 py-2"><span className="sr-only">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {shown.length === 0 && (
                  <tr>
                    <td colSpan={7} className="p-4 text-center text-sm text-text-muted">Aucun projecteur ne correspond au filtre.</td>
                  </tr>
                )}
                {shown.map((f) => {
                  const p = patch.profiles.find((x) => x.id === f.profile_id);
                  const mine = groupsOf(f.id);
                  const isSel = selected.includes(f.id);
                  return (
                    <tr key={f.id} className={`border-t border-border ${isSel ? "bg-surface-3" : ""}`}>
                      <td className="px-2 py-1">
                        <input
                          type="checkbox"
                          aria-label={`Sélectionner ${f.name}`}
                          checked={isSel}
                          onChange={(e) => setSelected((s) => (e.target.checked ? [...s, f.id] : s.filter((x) => x !== f.id)))}
                          className="size-4 accent-[var(--luma-accent)]"
                        />
                      </td>
                      <td className="px-2 py-1">
                        <input
                          aria-label={`Nom de ${f.name}`}
                          defaultValue={f.name}
                          key={f.name}
                          maxLength={60}
                          onBlur={(e) => e.target.value.trim() && e.target.value !== f.name && void update({ ...f, name: e.target.value.trim() })}
                          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                          className="h-8 w-36 rounded-sm border border-transparent bg-transparent px-1.5 text-text hover:border-border-input focus:border-border-input"
                        />
                      </td>
                      <td className="max-w-40 truncate whitespace-nowrap px-2 py-1 text-text-muted" title={`${p?.manufacturer} ${p?.model} · ${f.mode_name}`}>
                        {p?.model} <span className="tabular text-xs">· {f.footprint} can.</span>
                      </td>
                      <td className="px-2 py-1">
                        <select
                          aria-label={`Univers de ${f.name}`}
                          value={f.universe}
                          onChange={(e) => void update({ ...f, universe: Number(e.target.value) })}
                          className="h-8 rounded-sm border border-border-input bg-surface-3 px-1.5 text-text"
                        >
                          {[1, 2, 3, 4].map((u) => (
                            <option key={u} value={u}>{u}</option>
                          ))}
                        </select>
                      </td>
                      <td className="px-2 py-1">
                        <span className="inline-flex items-center gap-1.5">
                          <NumberField label={`Adresse de ${f.name}`} hideLabel value={f.address} min={1} max={512} onChange={(address) => address !== f.address && void update({ ...f, address })} />
                          <span className="tabular text-xs text-text-muted">→ {f.address + f.footprint - 1}</span>
                          {overlapIds.has(f.id) && <TriangleAlert size={16} className="text-warning" aria-label="Chevauchement" />}
                        </span>
                      </td>
                      <td className="px-2 py-1">
                        <span className="inline-flex gap-1" role="group" aria-label={`Groupes de ${f.name}`}>
                          {patch.groups.map((g) => (
                            <Toggle
                              key={g.id}
                              pressed={mine.includes(g.id)}
                              title={g.name}
                              aria-label={`${g.name} : ${mine.includes(g.id) ? "membre" : "non membre"}`}
                              onPressedChange={async (on) => {
                                const next = on ? [...mine, g.id] : mine.filter((x) => x !== g.id);
                                const v = await run(link.patchSetGroups(f.id, next));
                                if (v) setView(v);
                              }}
                            >
                              {g.code}
                            </Toggle>
                          ))}
                        </span>
                      </td>
                      <td className="px-2 py-1 text-right">
                        <IconButton label={`Retirer ${f.name}`} icon={<Trash2 size={16} />} onClick={async () => apply(await run(link.patchDelete([f.id]), `${f.name} retiré (Ctrl+Z pour annuler)`))} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </section>

      <section aria-label="Placement et réglages" className="flex min-h-0 flex-col gap-2 overflow-auto rounded-md bg-surface p-3">
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Groupes</h2>
        <div className="flex flex-wrap gap-1">
          {patch.groups.map((g) => (
            <span key={g.id} className="inline-flex items-center">
              <Button
                size="sm"
                variant="secondary"
                aria-label={`Renommer le groupe ${g.code} · ${g.name}`}
                onClick={async () => {
                  const n = prompt(`Nom du groupe ${g.code}`, g.name);
                  if (n?.trim() && n !== g.name) apply(await run(link.groupRename(g.id, n)));
                }}
              >
                {g.code} · {g.name}
              </Button>
              {(g.code === "G" || g.code === "H") && (
                <IconButton
                  size="sm"
                  label={`Supprimer le groupe ${g.name}`}
                  icon={<Trash2 size={12} />}
                  onClick={async () => {
                    if (confirm(`Supprimer le groupe ${g.code} « ${g.name} » ?`)) apply(await run(link.groupDelete(g.id)));
                  }}
                />
              )}
            </span>
          ))}
          {patch.groups.length < 8 && (
            <Button
              size="sm"
              variant="ghost"
              icon={<Plus size={12} />}
              onClick={async () => {
                const n = prompt("Nom du nouveau groupe", "Lyres");
                if (n !== null) apply(await run(link.groupAdd(n)));
              }}
            >
              Groupe
            </Button>
          )}
        </div>
        <p className="text-xs text-text-muted">G et H servent de cibles aux effets et aux lyres ; la console affiche A à F.</p>

        {one && movers.has(one.id) && (
          <fieldset className="flex flex-col gap-2 rounded-md border border-border p-2">
            <legend className="px-1 text-xs font-semibold text-text-muted">Lyre : {one.name}</legend>
            <div className="flex flex-wrap gap-1">
              <Toggle pressed={one.settings.invert_pan} onPressedChange={(v) => setSettings(one, { invert_pan: v })}>Inverser pan</Toggle>
              <Toggle pressed={one.settings.invert_tilt} onPressedChange={(v) => setSettings(one, { invert_tilt: v })}>Inverser tilt</Toggle>
              <Toggle pressed={one.settings.swap} onPressedChange={(v) => setSettings(one, { swap: v })}>Échanger pan/tilt</Toggle>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <NumberField label="Pan min" unit="%" value={one.settings.pan_min} min={0} max={99} onChange={(v) => setSettings(one, { pan_min: v })} />
              <NumberField label="Pan max" unit="%" value={one.settings.pan_max} min={1} max={100} onChange={(v) => setSettings(one, { pan_max: v })} />
              <NumberField label="Tilt min" unit="%" value={one.settings.tilt_min} min={0} max={99} onChange={(v) => setSettings(one, { tilt_min: v })} />
              <NumberField label="Tilt max" unit="%" value={one.settings.tilt_max} min={1} max={100} onChange={(v) => setSettings(one, { tilt_max: v })} />
            </div>
          </fieldset>
        )}

        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Placement</h2>
        <div className="flex flex-wrap gap-1" role="group" aria-label="Aligner et répartir la sélection">
          <Button size="sm" variant="ghost" disabled={sel.length < 2} onClick={() => arrange("y", "align")}>Aligner en ligne</Button>
          <Button size="sm" variant="ghost" disabled={sel.length < 2} onClick={() => arrange("x", "align")}>Aligner en colonne</Button>
          <Button size="sm" variant="ghost" disabled={sel.length < 3} onClick={() => arrange("x", "spread")}>Répartir ↔</Button>
          <Button size="sm" variant="ghost" disabled={sel.length < 3} onClick={() => arrange("y", "spread")}>Répartir ↕</Button>
        </div>
        <p className="text-xs text-text-muted">Clic, Ctrl+clic ou rectangle pour sélectionner, glisser pour déplacer. Au clavier : Ctrl+A, flèches.</p>
        <div className="min-h-48 flex-1">
          <Plan2D fixtures={patch.fixtures} views={snap?.fixtures ?? []} editable selected={selected} onSelect={setSelected} onMove={(m) => void move(m)} />
        </div>
      </section>

      <FormDialog open={editing !== null} onOpenChange={(o) => !o && setEditing(null)} title={editing?.id ? `Modifier « ${editing.model} »` : "Nouveau profil"} width={760}>
        {editing && <ProfileEditor initial={editing} onSave={(p) => void saveProfile(p)} onCancel={() => setEditing(null)} />}
      </FormDialog>

      <FormDialog
        open={wizard !== null}
        onOpenChange={(o) => !o && setWizard(null)}
        title="Assistant de nouveau patch"
        description="Indiquez le nombre de projecteurs par position. Le patch actuel est remplacé (Ctrl+Z pour annuler) ; les adresses et univers sont choisis automatiquement."
        width={600}
      >
        {wizard && (
          <form
            className="flex flex-col gap-2"
            onSubmit={async (e) => {
              e.preventDefault();
              const v = await run(link.patchWizard(wizard), "Nouveau patch créé");
              if (v) {
                apply(v);
                setWizard(null);
              }
            }}
          >
            {wizard.map((r, i) => {
              const g = patch.groups.find((x) => x.id === r.group_id);
              const set = (c: Partial<WizardRow>) => setWizard(wizard.map((x, j) => (j === i ? { ...x, ...c } : x)));
              return (
                <fieldset key={r.group_id} className="flex items-end gap-2">
                  <legend className="sr-only">{g?.name}</legend>
                  <span className="w-36 truncate pb-2 text-sm">{g?.code} · {g?.name}</span>
                  <NumberField label="Nombre" value={r.count} min={0} max={64} onChange={(count) => set({ count })} />
                  <Select label="Modèle" value={r.profile_id} onChange={(profile_id) => set({ profile_id })} options={profiles.map((p) => ({ value: p.id, label: `${p.manufacturer === "Générique" ? "" : `${p.manufacturer} · `}${p.model}` }))} />
                </fieldset>
              );
            })}
            <div className="mt-2 flex items-center justify-end gap-2">
              <span className="mr-auto text-xs text-text-muted">{wizard.reduce((s, r) => s + r.count, 0)} projecteurs</span>
              <Button type="button" onClick={() => setWizard(null)}>Annuler</Button>
              <Button type="submit" variant="primary" disabled={wizard.every((r) => r.count === 0)}>Créer le patch</Button>
            </div>
          </form>
        )}
      </FormDialog>
    </div>
  );
}
