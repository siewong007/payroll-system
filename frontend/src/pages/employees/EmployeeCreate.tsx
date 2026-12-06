import { useNavigate } from 'react-router';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { getPayrollGroups } from '@/api/payroll';
import { usePermissions } from '@/hooks/usePermissions';
import { EmployeeFormContent } from './EmployeeFormModal';

export function EmployeeCreate() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canViewPayroll = can('view_payroll');

  const { data: payrollGroups } = useQuery({
    queryKey: ['payrollGroups'],
    queryFn: getPayrollGroups,
    enabled: canViewPayroll,
  });

  return (
    <EmployeeFormContent
      mode="create"
      variant="page"
      payrollGroups={payrollGroups}
      onClose={() => navigate('/employees')}
      queryClient={queryClient}
      canViewPayroll={canViewPayroll}
    />
  );
}
