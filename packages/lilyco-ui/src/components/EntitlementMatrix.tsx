export interface EntitlementRow {
  label: string;
  values: string[];
}

export interface EntitlementColumn {
  id: string;
  label: string;
  accentClass?: string;
}

export interface EntitlementMatrixProps {
  featureHeader: string;
  columns: EntitlementColumn[];
  rows: EntitlementRow[];
}

/**
 * Responsive plan entitlements comparison matrix:
 * renders a clean table on desktop (md+) and zero-overflow stacked cards on mobile.
 */
export function EntitlementMatrix({
  featureHeader,
  columns,
  rows,
}: EntitlementMatrixProps) {
  return (
    <>
      <div className="hidden md:block overflow-hidden rounded-xl border bg-card">
        <table className="w-full text-sm border-collapse">
          <thead>
            <tr className="border-b bg-muted/40 text-left text-xs text-muted-foreground">
              <th className="py-3 px-4 font-medium">{featureHeader}</th>
              {columns.map((col) => (
                <th
                  key={col.id}
                  className={`py-3 px-4 font-semibold ${col.accentClass || "text-foreground"}`}
                >
                  {col.label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y">
            {rows.map((row) => (
              <tr key={row.label} className="hover:bg-muted/20 transition-colors">
                <td className="py-3 px-4 text-xs font-medium text-muted-foreground">
                  {row.label}
                </td>
                {row.values.map((val, idx) => (
                  <td key={columns[idx]?.id ?? idx} className="py-3 px-4 text-xs font-medium">
                    {val}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="grid grid-cols-1 gap-2 md:hidden">
        {rows.map((row) => (
          <div key={row.label} className="rounded-xl border bg-card p-3.5 space-y-2">
            <div className="text-xs font-semibold text-foreground">{row.label}</div>
            <div
              className="grid gap-2 text-[11px]"
              style={{ gridTemplateColumns: `repeat(${columns.length}, minmax(0, 1fr))` }}
            >
              {columns.map((col, idx) => (
                <div key={col.id} className="rounded-lg bg-muted/50 p-2">
                  <div className={`mb-0.5 font-medium ${col.accentClass || "text-muted-foreground"}`}>
                    {col.label}
                  </div>
                  <div className="font-medium break-words">{row.values[idx] ?? "-"}</div>
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
    </>
  );
}
