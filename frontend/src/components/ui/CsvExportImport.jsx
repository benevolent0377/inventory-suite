import { useEffect, useState } from "react";
import { request } from "../../api/client";
import { notify } from "../../utils/notify";

function authHeaders() {
  const headers = {};
  const token = localStorage.getItem("inventory-token") || "";
  if (token) headers.Authorization = `Bearer ${token}`;
  if (localStorage.getItem("inventory-demo-db") === "true") headers["X-Demo-DB"] = "true";
  return headers;
}

// Admin-only CSV export/import panel for the tables shown in the UI.
export default function CsvExportImport() {
  const [csvTables, setCsvTables] = useState({ export: [], import: [] });
  const [csvExportTable, setCsvExportTable] = useState("products");
  const [csvImportTable, setCsvImportTable] = useState("products");
  const [csvFile, setCsvFile] = useState(null);
  const [csvStatus, setCsvStatus] = useState("");
  const [csvBusy, setCsvBusy] = useState(false);

  useEffect(() => {
    let active = true;
    request("/api/csv/tables")
      .then((data) => {
        if (active) setCsvTables(data);
      })
      .catch((err) => {
        if (active) setCsvStatus(err.message);
      });
    return () => { active = false; };
  }, []);

  async function downloadCsv() {
    setCsvStatus("");
    setCsvBusy(true);
    try {
      const response = await fetch(`/api/csv/${csvExportTable}/export`, { headers: authHeaders() });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        throw new Error(data.detail || `Export failed (${response.status})`);
      }
      const blob = await response.blob();
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = `${csvExportTable}.csv`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(url);
      setCsvStatus(`Exported ${csvExportTable}.csv`);
    } catch (err) {
      setCsvStatus(err.message);
    } finally {
      setCsvBusy(false);
    }
  }

  async function uploadCsv() {
    if (!csvFile) return;
    setCsvStatus("");
    setCsvBusy(true);
    try {
      const response = await fetch(`/api/csv/${csvImportTable}/import`, {
        method: "POST",
        headers: { ...authHeaders(), "Content-Type": "text/csv" },
        body: csvFile,
      });
      const data = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(data.detail || `Import failed (${response.status})`);
      setCsvStatus(`Imported ${csvImportTable}: ${data.inserted} inserted, ${data.updated} updated.`);
      setCsvFile(null);
      notify("CSV imported");
    } catch (err) {
      setCsvStatus(err.message);
    } finally {
      setCsvBusy(false);
    }
  }

  return (
    <section className="settings-section">
      <h3>CSV Export / Import</h3>
      <div className="form-row">
        <label>
          Table to export
          <select value={csvExportTable} onChange={(event) => setCsvExportTable(event.target.value)}>
            {csvTables.export.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </label>
        <button type="button" onClick={downloadCsv} disabled={csvBusy || !csvTables.export.length}>
          {csvBusy ? "Working..." : "Export CSV"}
        </button>
      </div>
      <div className="form-row">
        <label>
          Table to import
          <select value={csvImportTable} onChange={(event) => setCsvImportTable(event.target.value)}>
            {csvTables.import.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
        </label>
        <label>
          CSV file
          <input
            type="file"
            accept=".csv,text/csv"
            onChange={(event) => setCsvFile(event.target.files?.[0] || null)}
          />
        </label>
        <button type="button" onClick={uploadCsv} disabled={csvBusy || !csvFile}>
          Import CSV
        </button>
      </div>
      <p className="muted">
        Import updates rows whose id already exists and inserts new rows. Nothing is imported if any row fails.
        Users and activity logs are export-only, and passkeys are never exported.
      </p>
      {csvStatus && <p>{csvStatus}</p>}
    </section>
  );
}
