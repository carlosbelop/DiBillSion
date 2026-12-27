-- Groups belong to accounts (ADR 0011). A device that hasn't signed in keeps its own rows in
-- group_members; signing in turns them into the account's.

CREATE TABLE group_users (
    group_id  UUID NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
    user_id   UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    joined_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (group_id, user_id)
);
CREATE INDEX group_users_user ON group_users (user_id);

-- The owner is an account, or a device that hasn't signed in: exactly one of them.
ALTER TABLE groups ALTER COLUMN owner DROP NOT NULL;
ALTER TABLE groups ADD COLUMN owner_user UUID REFERENCES users (id);
CREATE INDEX groups_owner ON groups (owner);

-- Devices that signed in before this migration.
INSERT INTO group_users (group_id, user_id, joined_at)
SELECT m.group_id, d.user_id, min(m.joined_at)
FROM group_members m JOIN devices d ON d.id = m.device_id
WHERE d.user_id IS NOT NULL
GROUP BY m.group_id, d.user_id;
DELETE FROM group_members m USING devices d WHERE d.id = m.device_id AND d.user_id IS NOT NULL;
UPDATE groups g SET owner_user = d.user_id, owner = NULL
FROM devices d WHERE d.id = g.owner AND d.user_id IS NOT NULL;

ALTER TABLE groups ADD CONSTRAINT groups_one_owner CHECK (num_nonnulls(owner, owner_user) = 1);

-- "Who am I": the person an account chose in a group. Several accounts may choose the same one.
-- Goes away with the account or its membership.
CREATE TABLE group_claims (
    group_id   UUID NOT NULL,
    user_id    UUID NOT NULL,
    member_id  UUID NOT NULL,
    claimed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (group_id, user_id),
    FOREIGN KEY (group_id, user_id) REFERENCES group_users (group_id, user_id) ON DELETE CASCADE
);

-- Finds deleted groups, which my groups list leaves out.
CREATE INDEX ops_group_deleted ON ops (group_id) WHERE entity = 'group' AND field IS NULL;
