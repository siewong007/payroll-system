import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AttendanceRecordWithEmployee } from '@/api/attendance';

const attendanceApiMocks = vi.hoisted(() => ({
  createManualAttendance: vi.fn(),
  updateAttendanceRecord: vi.fn(),
}));

vi.mock('@/api/attendance', () => attendanceApiMocks);

import { EditAttendanceModal } from '@/pages/attendance/AttendanceRecordModals';

const autoClosedRecord: AttendanceRecordWithEmployee = {
  id: 'rec-auto-1',
  company_id: 'comp-1',
  employee_id: 'emp-1',
  employee_number: 'E001',
  full_name: 'Siti Aisyah',
  department: 'Front Desk',
  check_in_at: '2026-12-14T01:02:37Z',
  check_out_at: '2026-12-14T06:15:44Z',
  method: 'qr_code',
  status: 'present',
  latitude: null,
  longitude: null,
  checkout_latitude: null,
  checkout_longitude: null,
  notes: null,
  hours_worked: '0',
  overtime_hours: '0',
  is_outside_geofence: false,
  is_offsite_network: null,
  check_in_device_label: null,
  check_out_device_label: null,
  is_untrusted_device: false,
  anomaly_flags: ['auto_closed'],
  auto_closed_at: '2026-12-15T00:00:00Z',
  created_at: '2026-12-14T01:02:37Z',
};

function renderModal(record: AttendanceRecordWithEmployee = autoClosedRecord) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={queryClient}>
      <EditAttendanceModal record={record} onClose={onClose} timeZone="Asia/Kuala_Lumpur" />
    </QueryClientProvider>,
  );
  return { onClose };
}

beforeEach(() => {
  attendanceApiMocks.updateAttendanceRecord.mockReset().mockResolvedValue(autoClosedRecord);
});

describe('EditAttendanceModal', () => {
  it('omits unchanged timestamps on notes-only edits so seconds truncation does not clear auto_closed_at', async () => {
    const { onClose } = renderModal();

    fireEvent.change(screen.getByLabelText(/notes/i), {
      target: { value: 'Waiting for supervisor confirmation' },
    });
    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: 'Recorded follow-up note' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    await waitFor(() => expect(attendanceApiMocks.updateAttendanceRecord).toHaveBeenCalledOnce());
    const [id, payload] = attendanceApiMocks.updateAttendanceRecord.mock.calls[0];
    expect(id).toBe('rec-auto-1');
    expect(payload).not.toHaveProperty('check_in_at');
    expect(payload).not.toHaveProperty('check_out_at');
    expect(payload).toMatchObject({
      status: 'present',
      notes: 'Waiting for supervisor confirmation',
      reason: 'Recorded follow-up note',
    });
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it('sends check_out_at when the administrator modifies the check-out time', async () => {
    renderModal();

    const checkOutInput = screen.getByLabelText(/check out/i);
    fireEvent.change(checkOutInput, { target: { value: '2026-12-14T18:05' } });
    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: 'Confirmed departure time' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    await waitFor(() => expect(attendanceApiMocks.updateAttendanceRecord).toHaveBeenCalledOnce());
    const [, payload] = attendanceApiMocks.updateAttendanceRecord.mock.calls[0];
    expect(payload).not.toHaveProperty('check_in_at');
    expect(payload.check_out_at).toBe('2026-12-14T10:05:00.000Z');
  });

  it('requires a correction reason before saving', async () => {
    renderModal();

    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: '   ' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    expect(
      await screen.findByText(/please give a reason for this correction/i),
    ).toBeInTheDocument();
    expect(attendanceApiMocks.updateAttendanceRecord).not.toHaveBeenCalled();
  });

  it("submits a correction for the signed-in administrator's own attendance record", async () => {
    const ownRecord: AttendanceRecordWithEmployee = {
      ...autoClosedRecord,
      employee_id: 'emp-self',
      employee_number: 'EMP01',
      full_name: 'Siow Sing Mee',
    };
    const { onClose } = renderModal(ownRecord);

    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: '改正出勤時間' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    await waitFor(() => expect(attendanceApiMocks.updateAttendanceRecord).toHaveBeenCalledOnce());
    const [id, payload] = attendanceApiMocks.updateAttendanceRecord.mock.calls[0];
    expect(id).toBe('rec-auto-1');
    expect(payload).toMatchObject({
      status: 'present',
      reason: '改正出勤時間',
    });
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it('opens from a My Attendance history row that has no employee name fields', async () => {
    const ownHistoryRecord = {
      id: autoClosedRecord.id,
      check_in_at: autoClosedRecord.check_in_at,
      check_out_at: autoClosedRecord.check_out_at,
      status: autoClosedRecord.status,
      notes: autoClosedRecord.notes,
      full_name: 'Salim Manager',
    };
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <EditAttendanceModal record={ownHistoryRecord} onClose={vi.fn()} timeZone="Asia/Kuala_Lumpur" />
      </QueryClientProvider>,
    );

    expect(screen.getByText('Salim Manager')).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: 'Corrected late clock-out' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    await waitFor(() => expect(attendanceApiMocks.updateAttendanceRecord).toHaveBeenCalledOnce());
    expect(attendanceApiMocks.updateAttendanceRecord.mock.calls[0][0]).toBe('rec-auto-1');
  });

  it('shows the translated self-edit forbidden message when the API still rejects the save', async () => {
    attendanceApiMocks.updateAttendanceRecord.mockRejectedValue({
      response: {
        status: 403,
        data: {
          error:
            'You cannot modify your own attendance record. Ask another administrator, or a super admin, to correct it.',
        },
      },
    });
    renderModal();

    fireEvent.change(screen.getByLabelText(/reason/i), {
      target: { value: 'Corrected clock-in' },
    });
    fireEvent.click(screen.getByRole('button', { name: /save changes/i }));

    expect(
      await screen.findByRole('alert'),
    ).toHaveTextContent(
      'You cannot modify your own attendance record. Ask another administrator, or a super admin, to correct it.',
    );
  });
});
