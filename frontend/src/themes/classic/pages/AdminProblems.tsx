import type { View } from '@/theme/pages';
import { AdminLayout } from '../Layout';
import { Catalog } from './Catalog';
const AdminProblems: View<'AdminProblems'> = ({ model }) => (
  <AdminLayout>
    <Catalog model={model} admin />
  </AdminLayout>
);
export default AdminProblems;
