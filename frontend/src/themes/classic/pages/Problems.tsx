import type { View } from '@/theme/pages';
import { Layout } from '../Layout';
import { Catalog } from './Catalog';
const Problems: View<'Problems'> = ({ model }) => (
  <Layout>
    <Catalog model={model} />
  </Layout>
);
export default Problems;
