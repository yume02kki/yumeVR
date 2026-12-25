use yume_common::{Pose, Position};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub columns: [[f32; 4]; 4],
}

impl Matrix {
    pub fn from_columns(x: Position, y: Position, z: Position, moved: Position) -> Matrix {
        Matrix {
            columns: [
                [x.x, x.y, x.z, 0.0],
                [y.x, y.y, y.z, 0.0],
                [z.x, z.y, z.z, 0.0],
                [moved.x, moved.y, moved.z, 1.0],
            ],
        }
    }

    pub fn from_pose(pose: Pose) -> Matrix {
        let x = pose.rotation.turn(axis(1.0, 0.0, 0.0));
        let y = pose.rotation.turn(axis(0.0, 1.0, 0.0));
        let z = pose.rotation.turn(axis(0.0, 0.0, 1.0));
        Matrix::from_columns(x, y, z, pose.position)
    }

    pub fn stretch(width: f32, height: f32) -> Matrix {
        let nowhere = axis(0.0, 0.0, 0.0);
        Matrix::from_columns(
            axis(width, 0.0, 0.0),
            axis(0.0, height, 0.0),
            axis(0.0, 0.0, 1.0),
            nowhere,
        )
    }

    pub fn eye_picture(half_field_of_view: f32, nearest: f32) -> Matrix {
        let zoom = 1.0 / half_field_of_view.tan();
        Matrix {
            columns: [
                [zoom, 0.0, 0.0, 0.0],
                [0.0, -zoom, 0.0, 0.0],
                [0.0, 0.0, -1.0, -1.0],
                [0.0, 0.0, -nearest, 0.0],
            ],
        }
    }

    pub fn after(self, first: Matrix) -> Matrix {
        let mut columns = [[0.0; 4]; 4];
        for (column, first_column) in first.columns.iter().enumerate() {
            columns[column] = self.place(*first_column);
        }
        Matrix { columns }
    }

    pub fn place(self, point: [f32; 4]) -> [f32; 4] {
        let mut placed = [0.0; 4];
        for (row, value) in placed.iter_mut().enumerate() {
            for (column, part) in point.iter().enumerate() {
                *value += self.columns[column][row] * part;
            }
        }
        placed
    }

    pub fn as_numbers(self) -> [f32; 16] {
        let mut numbers = [0.0; 16];
        for (column, values) in self.columns.iter().enumerate() {
            numbers[column * 4..column * 4 + 4].copy_from_slice(values);
        }
        numbers
    }
}

fn axis(x: f32, y: f32, z: f32) -> Position {
    Position { x, y, z }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    use yume_common::Rotation;

    fn assert_close(found: [f32; 4], wanted: [f32; 4]) {
        for place in 0..4 {
            assert!(
                (found[place] - wanted[place]).abs() < 1e-5,
                "{found:?} is not {wanted:?}"
            );
        }
    }

    #[test]
    fn a_pose_matrix_turns_then_moves() {
        let pose = Pose {
            position: axis(1.0, 2.0, 3.0),
            rotation: Rotation::to_the_left(FRAC_PI_2),
        };

        let placed = Matrix::from_pose(pose).place([0.0, 0.0, -1.0, 1.0]);

        assert_close(placed, [0.0, 2.0, 3.0, 1.0]);
    }

    #[test]
    fn the_first_matrix_is_used_first() {
        let moved = Matrix::from_pose(Pose {
            position: axis(10.0, 0.0, 0.0),
            rotation: Rotation::NONE,
        });
        let stretched = Matrix::stretch(2.0, 3.0);

        let placed = moved.after(stretched).place([1.0, 1.0, 0.0, 1.0]);

        assert_close(placed, [12.0, 3.0, 0.0, 1.0]);
    }

    #[test]
    fn a_point_at_the_edge_of_the_view_lands_on_the_edge_of_the_picture() {
        let picture = Matrix::eye_picture(FRAC_PI_4, 0.05);

        let top_right = picture.place([2.0, 2.0, -2.0, 1.0]);

        assert_close(top_right, [2.0, -2.0, 1.95, 2.0]);
    }

    #[test]
    fn numbers_go_column_after_column() {
        let numbers = Matrix::stretch(2.0, 3.0).as_numbers();

        assert_eq!(numbers[0], 2.0);
        assert_eq!(numbers[5], 3.0);
        assert_eq!(numbers[15], 1.0);
    }
}
