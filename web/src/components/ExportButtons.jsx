import { useState } from 'react';
import { FileSpreadsheet, FileText, Download } from 'lucide-react';
import { downloadExport } from '../api.js';
import { Spinner, useToast } from './ui.jsx';

const FORMATS = [
  { value: 'xlsx', label: 'Excel sheet', icon: FileSpreadsheet },
  { value: 'pdf', label: 'PDF', icon: FileText },
  { value: 'csv', label: 'CSV', icon: Download },
];

export default function ExportButtons({ kind, params, disabled = false }) {
  const toast = useToast();
  const [busy, setBusy] = useState('');

  const handle = async (format) => {
    if (busy) return;
    setBusy(format);
    try {
      const filename = await downloadExport(kind, { ...params, format });
      toast.success(`Exported ${filename}.`);
    } catch (error) {
      toast.error(error.message);
    } finally {
      setBusy('');
    }
  };

  return (
    <span className="export-group">
      {FORMATS.map(({ value, label, icon: Icon }) => (
        <button
          key={value}
          type="button"
          className="btn btn-secondary"
          onClick={() => handle(value)}
          disabled={disabled || Boolean(busy)}
          title={`Export as ${label}`}
        >
          {busy === value ? <Spinner size={16} /> : <Icon size={16} />}
          <span>{label}</span>
        </button>
      ))}
    </span>
  );
}
