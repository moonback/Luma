import { useEffect, useState } from "react";
import { Plus, Trash2, TriangleAlert, Undo2, Redo2 } from "lucide-react";
import { Button, IconButton, Toggle } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import type { EngineLink } from "../engine/link";
import type { Fixture, PatchView as PV, Profile, Snapshot } from "../engine/types";
import { Plan2D } from "./Plan2D";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

/** Patch réduit (S09 + S11) : ajouter des projecteurs génériques, adresses, univers, groupes, placement. */
export function PatchView({ link, view, setView, snap, run }: { link: EngineLink; view: PV; setView: (v: PV) => void; snap: Snapshot | null; run: Run }) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [profileQuery, setProfileQuery] = useState("");
  const [libraryBusy, setLibraryBusy] = useState(false);
  const [profileId, setProfileId] = useState("generic-rgb");
  const [count, setCount] = useState(4);
  const [universe, setUniverse] = useState("1");
  const [autoAddr, setAutoAddr] = useState(true);
  const [address, setAddress] = useState(1);
  const [group, setGroup] = useState("grp-A");
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(null);

  useEffect(() => {
    void link.librarySearch("", 100).then(setProfiles);
  }, [link]);

  useEffect(() => {
    const query = profileQuery.trim();
    let active = true;
    if (!query) {
      void link.librarySearch("", 100).then((items) => { if (active) setProfiles(items); });
      setLibraryBusy(false);
      return () => { active = false; };
    }
    setLibraryBusy(true);
    const timer = window.setTimeout(() => {
      void link.librarySearch(query, 100)
        .then((items) => {
          if (!active) return;
          setProfiles(items);
          if (items.length && !items.some((p) => p.id === profileId)) setProfileId(items[0].id);
        })
        .catch(() => { if (active) setProfiles([]); })
        .finally(() => { if (active) setLibraryBusy(false); });
    }, 180);
    return () => { active = false; window.clearTimeout(timer); };
  }, [link, profileQuery, profileId]);

  const undo = async () => { const v = await run(link.patchUndo()); if (v) setView(v); };
  const redo = async () => { const v = await run(link.patchRedo()); if (v) setView(v); };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      const target = event.target as HTMLElement | null;
      if (target?.isContentEditable) return;
      if (event.key.toLowerCase() === "z" && !event.shiftKey) { event.preventDefault(); void undo(); }
      else if (event.key.toLowerCase() === "y" || (event.key.toLowerCase() === "z" && event.shiftKey)) { event.preventDefault(); void redo(); }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [link, setView, view]);

  const { patch, overlaps } = view;
  const overlapIds = new Set(overlaps.flat());
  const profile = profiles.find((p) => p.id === profileId);
  const footprint = profile?.modes[0].channels.length ?? 0;
  const groupsOf = (id: string) => patch.groups.filter((g) => g.members.includes(id)).map((g) => g.id);
  const update = async (f: Fixture) => {
    const v = await run(link.patchUpdate(f));
    if (v) setView(v);
    else setView({ ...view }); // erreur : on réaffiche les valeurs du show
  };

  const importQxf = async (file: File | undefined) => {
    if (!file) return;
    const xml = await file.text();
    const imported = await run(link.libraryImportQxf(xml), "Profil QXF importé dans la bibliothèque");
    if (imported) {
      setProfileQuery(imported.model);
      setProfiles(await link.librarySearch(imported.model, 100));
      setProfileId(imported.id);
    }
  };

  const importOfl = async (files: FileList | null) => {
    if (!files?.length) return;
    const documents = await Promise.all(Array.from(files).map((file) => file.text()));
    const imported = await run(
      link.libraryImportOflBatch(documents),
      `${documents.length} profil${documents.length > 1 ? "s" : ""} OFL importé${documents.length > 1 ? "s" : ""}`,
    );
    if (imported?.length) {
      setProfileQuery("");
      setProfiles(await link.librarySearch(imported[0].model, 100));
      setProfileId(imported[0].id);
    }
  };

  const add = async () => {
    const v = await run(
      link.patchAdd({
        profile_id: profileId,
        profile: profile ?? null,
        mode_name: null,
        count,
        universe: Number(universe),
        address: autoAddr ? null : address,
        group_id: group || null,
        name: name.trim() || null,
      }),
      `${count} projecteur${count > 1 ? "s" : ""} ajouté${count > 1 ? "s" : ""}`,
    );
    if (v) setView(v);
  };

  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(0,1fr)_340px] gap-1">
      <section aria-label="Patch" className="flex min-h-0 flex-col gap-3 rounded-md bg-surface p-3">
        <form
          className="flex flex-wrap items-end gap-3 rounded-md bg-surface-2 p-3"
          onSubmit={(e) => {
            e.preventDefault();
            void add();
          }}
        >
          <IconButton label="Annuler (Ctrl+Z)" icon={<Undo2 size={16} />} onClick={() => void undo()} />
          <IconButton label="Rétablir (Ctrl+Y)" icon={<Redo2 size={16} />} onClick={() => void redo()} />
          <label className="flex flex-col gap-1 text-xs text-text-muted">
            Rechercher dans la bibliothèque
            <input
              value={profileQuery}
              onChange={(e) => setProfileQuery(e.target.value)}
              placeholder="Fabricant ou modèle…"
              className="h-8 w-44 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
            />
            {libraryBusy && <span className="text-[10px]">Recherche…</span>}
          </label>
          <Select
            label="Modèle"
            value={profileId}
            onChange={setProfileId}
            options={profiles.map((p) => ({ value: p.id, label: `${p.model} (${p.modes[0].channels.length} can.)` }))}
          />
          <NumberField label="Nombre" value={count} onChange={setCount} min={1} max={64} />
          <Select label="Univers" value={universe} onChange={setUniverse} options={[1, 2, 3, 4].map((u) => ({ value: String(u), label: `Univers ${u}` }))} />
          <div className="flex flex-col gap-1">
            <label className="inline-flex items-center gap-1.5 text-xs text-text-muted">
              <input type="checkbox" checked={autoAddr} onChange={(e) => setAutoAddr(e.target.checked)} className="size-4 accent-[var(--luma-accent)]" />
              Adresse automatique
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
          <Select
            label="Groupe"
            value={group}
            onChange={setGroup}
            options={[{ value: "", label: "Aucun" }, ...patch.groups.map((g) => ({ value: g.id, label: `${g.code} · ${g.name}` }))]}
          />
          <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
            Nom (facultatif)
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={60}
              placeholder={profile?.model}
              className="h-8 w-40 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-text-muted">
            Importer QXF
            <input
              type="file"
              accept=".qxf,application/xml,text/xml"
              aria-label="Importer un profil QLC+ QXF"
              className="max-w-40 text-xs file:mr-2 file:rounded-sm file:border file:border-border-input file:bg-surface-3 file:px-2 file:py-1 file:text-text"
              onChange={(e) => { void importQxf(e.currentTarget.files?.[0]); e.currentTarget.value = ""; }}
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-text-muted">
            Importer OFL JSON
            <input
              type="file"
              accept=".json,application/json"
              multiple
              aria-label="Importer un ou plusieurs profils Open Fixture Library JSON"
              className="max-w-40 text-xs file:mr-2 file:rounded-sm file:border file:border-border-input file:bg-surface-3 file:px-2 file:py-1 file:text-text"
              onChange={(e) => { void importOfl(e.currentTarget.files); e.currentTarget.value = ""; }}
            />
          </label>
          <Button type="submit" variant="primary" icon={<Plus size={16} />}>
            Ajouter
          </Button>
        </form>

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
              <thead className="sticky top-0 bg-surface-2 text-left text-xs text-text-muted uppercase">
                <tr>
                  <th className="px-2 py-2 font-semibold">Nom</th>
                  <th className="px-2 py-2 font-semibold">Modèle</th>
                  <th className="px-2 py-2 font-semibold">Univers</th>
                  <th className="px-2 py-2 font-semibold">Adresse</th>
                  <th className="px-2 py-2 font-semibold">Groupes</th>
                  <th className="px-2 py-2"><span className="sr-only">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {patch.fixtures.map((f) => {
                  const p = patch.profiles.find((x) => x.id === f.profile_id);
                  const mine = groupsOf(f.id);
                  return (
                    <tr
                      key={f.id}
                      onClick={() => setSelected(f.id)}
                      className={`border-t border-border ${selected === f.id ? "bg-surface-3" : ""}`}
                    >
                      <td className="px-2 py-1">
                        <input
                          aria-label={`Nom de ${f.name}`}
                          defaultValue={f.name}
                          key={f.name}
                          maxLength={60}
                          onBlur={(e) => e.target.value.trim() && e.target.value !== f.name && void update({ ...f, name: e.target.value.trim() })}
                          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                          className="h-8 w-44 rounded-sm border border-transparent bg-transparent px-1.5 text-text hover:border-border-input focus:border-border-input"
                        />
                      </td>
                      <td className="whitespace-nowrap px-2 py-1 text-text-muted">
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
                        <IconButton
                          label={`Retirer ${f.name}`}
                          icon={<Trash2 size={16} />}
                          onClick={async () => {
                            const v = await run(link.patchDelete([f.id]), `${f.name} retiré`);
                            if (v) setView(v);
                          }}
                        />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </section>

      <section aria-label="Placement sur le plan" className="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3">
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Placement : glisser pour déplacer</h2>
        <div className="min-h-0 flex-1">
          <Plan2D
            fixtures={patch.fixtures}
            views={snap?.fixtures ?? []}
            editable
            selected={selected}
            onSelect={setSelected}
            onMove={(id, x, y) => {
              const f = patch.fixtures.find((z) => z.id === id);
              if (f) void update({ ...f, pos2d_x: x, pos2d_y: y });
            }}
          />
        </div>
      </section>
    </div>
  );
}
