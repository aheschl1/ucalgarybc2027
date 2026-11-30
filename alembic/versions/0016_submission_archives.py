"""submission archives

Revision ID: 0016
Revises: 0015
Create Date: 2026-11-30 17:36:40.308540
"""

from collections.abc import Sequence

from alembic import op

revision: str = '0016'
down_revision: str | Sequence[str] | None = '0015'
branch_labels: str | Sequence[str] | None = None
depends_on: str | Sequence[str] | None = None


def upgrade() -> None:
    # new column archived_at to soft delete bot submissions
    op.execute("alter table submissions add column archived_at timestamptz")

    
def downgrade() -> None:
    op.execute("alter table submissions drop column archived_at")
